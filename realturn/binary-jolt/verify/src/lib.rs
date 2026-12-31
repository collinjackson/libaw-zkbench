//! Checks a Binary Jolt proof of one turn away from the prover: either every chunk proof and seam
//! ("flat"), or the one recursive root proof. Built on Binary Jolt's own verifier crates; its root
//! verifier is included as it is. The caller supplies what it trusts in `Trusted`.
use binary_jolt_verifier::{
    admission::{descriptor::{rows, DescriptorDigest}, Admission, ContinuationPolicy, DescriptorPolicy},
    advice::AdvicePolicy,
    join::{compose, ChunkBytes, ExecutionStatement, FlatBytes, NoObserver},
    key::ProgramKey,
    statement::Statement,
    whir::WhirBits,
};
use common::jolt_device::{JoltDevice, MemoryConfig, MemoryLayout};
use continuation::{KeyRoute, Request};
use keccak_rv_verifier_guest::{aggregator, continuation, envelope, recursion_union};
use recursion_root::{verify_root, RecursionPolicy, RootPin, RootVerification};

#[path = "../../../../../binary-jolt/crates/binary-jolt-recursion/src/recursion_root.rs"]
#[allow(dead_code, unexpected_cfgs)]
mod recursion_root;

/// recursion_root.rs names this type for replays that only the prover makes.
mod guest {
    use core::{convert::Infallible, marker::PhantomData};
    #[derive(Clone, Copy)]
    pub struct ScopedFrameInput<'a>(Infallible, PhantomData<&'a ()>);
    impl ScopedFrameInput<'_> {
        pub fn preprocessing<T>(self, _: T) -> T {
            match self.0 {}
        }
        pub fn check<A>(&self, _: A, _: Option<&[u8; 32]>) -> Result<(), ()> {
            match self.0 {}
        }
    }
}

/// What the person checking already knows, none of it taken from the prover.
pub struct Trusted {
    /// Digest of the program key, which our guest's ELF determines.
    pub program: [u8; 32],
    /// Digest of Binary Jolt's node program key (recursion only).
    pub node: [u8; 32],
    /// Binary Jolt's registration row, by digest.
    pub row: [u8; 32],
    /// Bytes of the program's image, for the memory layout.
    pub program_size: u64,
    /// SHA-256 of the turn's journal, which the guest outputs.
    pub output: [u8; 32],
}

pub type Check<T = ()> = Result<T, String>;

fn device(t: &Trusted) -> Check<JoltDevice> {
    let memory_layout = MemoryLayout::try_new(&MemoryConfig {
        max_input_size: 32,
        max_output_size: 32,
        max_trusted_advice_size: 0,
        max_untrusted_advice_size: 128 << 10,
        stack_size: 1 << 20,
        heap_size: 64 << 20,
        program_size: Some(t.program_size),
    })
    .map_err(|e| format!("layout: {e}"))?;
    Ok(JoltDevice { memory_layout, outputs: t.output.to_vec(), ..JoltDevice::default() })
}

/// The run claimed is ours: the layout, no public input, the expected output, no panic.
fn check_device(t: &Trusted, got: &JoltDevice) -> Check {
    let want = device(t)?;
    if got.outputs != want.outputs {
        return Err("the proof is for another output".into());
    }
    if got != &want {
        return Err(format!("the proof is for another run: {got:?}"));
    }
    Ok(())
}

fn admit(t: &Trusted, row: &[u8], policy: DescriptorPolicy) -> Check<Admission> {
    let admission = Admission::admit(policy, row).map_err(|e| format!("row: {e}"))?;
    admission.resolve_row(&DescriptorDigest(t.row)).map_err(|e| format!("another row: {e}"))?;
    Ok(admission)
}

/// Every chunk proof, every seam. `release` asks for Binary Jolt's certified parameters only.
pub fn flat(t: &Trusted, row: &[u8], chunks: &[(Vec<u8>, Vec<u8>)], release: bool) -> Check {
    let requests = chunks
        .iter()
        .enumerate()
        .map(|(i, (context, request))| Request::parse(request, context).map_err(|e| format!("chunk {i}: {e}")))
        .collect::<Check<Vec<_>>>()?;
    let first = requests.first().ok_or("no chunks")?;
    if first.chunk_count as usize != chunks.len() {
        return Err("chunks are missing".into());
    }
    let policy = if release { DescriptorPolicy::release() } else { DescriptorPolicy::with_continuations(first.chunk_cap) };
    let admission = admit(t, row, policy)?;
    let device = device(t)?;
    let proofs: Vec<_> = requests.iter().map(|r| ChunkBytes { statement: &r.statement, proof: r.proof }).collect();
    let certificates: Vec<_> = requests.iter().filter_map(|r| r.incoming.as_ref().map(|p| p.certificate)).collect();
    first
        .with_admission(KeyRoute::Framed(&admission), |preprocessing, _| {
            if preprocessing.key().map(|k| *k.digest()) != Some(t.program) {
                return Err("the proof is for another program".to_string());
            }
            check_device(t, &first.statement.device)?;
            let execution =
                ExecutionStatement { statement: Statement { device, continuation: None }, n_max: first.chunk_cap };
            compose(
                FlatBytes {
                    preprocessing: &preprocessing,
                    execution: &execution,
                    chunks: &proofs,
                    certificates: &certificates,
                    policy: AdvicePolicy::Require,
                    expected_advice: None,
                    expected_halt_pc: None,
                },
                NoObserver,
            )
            .map_err(|e| e.to_string())
        })
        .map_err(|e| format!("admission: {e}"))?
}

fn node_digest(key: &[u8]) -> Option<[u8; 32]> {
    let row = rows::node().ok()?;
    let admission = Admission::admit(DescriptorPolicy::release(), &row.encode()).ok()?;
    let key = ProgramKey::<WhirBits>::from_bytes_descriptor(&(), row.digest(), key, &admission).ok()?;
    Some(*key.digest())
}

/// The one root proof. `context` and `request` name the execution: they are checked, not trusted.
pub fn root(t: &Trusted, row: &[u8], context: &[u8], request: &[u8], node_key: &[u8], root: &[u8]) -> Check<u32> {
    let first = Request::parse(request, context).map_err(|e| format!("request: {e}"))?;
    check_device(t, &first.statement.device)?;
    let continuation = ContinuationPolicy::Experimental { chunk_cap: first.chunk_cap };
    admit(t, row, DescriptorPolicy { continuation, ..DescriptorPolicy::release() })?;
    if node_digest(node_key) != Some(t.node) {
        return Err("another node program".into());
    }
    let pin = RootPin { base_key_digest: hex::encode(t.program) };
    let v = RootVerification { chunk_context: context, chunk_request: request, base_descriptor: row, node_key, pin: &pin };
    let ok = verify_root(&v, root, continuation, RecursionPolicy::Experimental).map_err(|e| e.to_string())?;
    if ok.chunk_count != first.chunk_count {
        return Err("the root covers another chunk count".into());
    }
    Ok(ok.chunk_count)
}

/// What a proof claims, in the order of PINS. Compare the program's digest and size with your own
/// build of the guest before pinning them.
pub fn claims(row: &[u8], node_key: &[u8], context: &[u8], request: &[u8]) -> Check<[String; 4]> {
    let first = Request::parse(request, context).map_err(|e| format!("request: {e}"))?;
    let policy = DescriptorPolicy::with_continuations(first.chunk_cap);
    let admitted = policy.admit(row).map_err(|e| format!("row: {e}"))?;
    let admission = Admission::admit(policy, row).map_err(|e| format!("row: {e}"))?;
    let program = first
        .with_admission(KeyRoute::Framed(&admission), |p, _| p.key().map(|k| *k.digest()))
        .map_err(|e| format!("admission: {e}"))?
        .ok_or("no key")?;
    Ok([
        hex::encode(program),
        hex::encode(node_digest(node_key).ok_or("node key")?),
        hex::encode(admitted.digest().0),
        first.statement.device.memory_layout.program_size.to_string(),
    ])
}

/// For a browser: write the parts, each as a u32 length and its bytes, at `buffer(len)`, call
/// `check_root(len)` (0 means accepted), and read the reason at `message()`. The parts are PINS
/// (text), the output, the row, the first chunk's context and request, the node key and the root.
#[cfg(target_family = "wasm")]
mod web {
    use super::*;
    static mut BUFFER: Vec<u8> = Vec::new();
    static mut MESSAGE: Vec<u8> = Vec::new();

    #[no_mangle]
    #[allow(static_mut_refs)]
    pub extern "C" fn buffer(len: usize) -> *mut u8 {
        unsafe {
            BUFFER = vec![0; len];
            BUFFER.as_mut_ptr()
        }
    }
    #[no_mangle]
    #[allow(static_mut_refs)]
    pub extern "C" fn message() -> *const u8 {
        unsafe { MESSAGE.as_ptr() }
    }
    fn run(mut b: &[u8]) -> Check<u32> {
        let mut parts = Vec::new();
        while !b.is_empty() {
            let (n, rest) = b.split_first_chunk::<4>().ok_or("short")?;
            let n = u32::from_le_bytes(*n) as usize;
            parts.push(rest.get(..n).ok_or("short")?);
            b = &rest[n..];
        }
        let [pins, output, row, context, request, node_key, frame] = parts[..] else { return Err("parts".into()) };
        let pins: Vec<&str> = core::str::from_utf8(pins).map_err(|e| e.to_string())?.lines().collect();
        let digest = |i: usize| -> Check<[u8; 32]> {
            hex::decode(pins.get(i).ok_or("pins")?).ok().and_then(|v| v.try_into().ok()).ok_or("pins".to_string())
        };
        let t = Trusted {
            program: digest(0)?,
            node: digest(1)?,
            row: digest(2)?,
            program_size: pins.get(3).and_then(|s| s.parse().ok()).ok_or("pins")?,
            output: output.try_into().map_err(|_| "output")?,
        };
        root(&t, row, context, request, node_key, frame)
    }
    #[no_mangle]
    #[allow(static_mut_refs)]
    pub extern "C" fn check_root(len: usize) -> i32 {
        unsafe {
            let r = run(&BUFFER[..len]);
            let code = r.is_err() as i32;
            MESSAGE = r.map_or_else(|e| e, |n| format!("{n} chunks")).into_bytes();
            MESSAGE.push(0);
            code
        }
    }
}
