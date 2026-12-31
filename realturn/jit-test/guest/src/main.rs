// Can a RISC Zero guest run code it wrote to its own memory? Input: RV32IM words (none for the
// default). The guest copies them to the heap, calls them as f(20, 1), and commits the result;
// then it rewrites the code in place and calls it again.
use risc0_zkvm::guest::env;
use std::io::Read;

fn call(code: &[u32], a: u32, b: u32) -> u32 {
    // SAFETY: the words are a leaf function in the C calling convention.
    let f: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(code.as_ptr()) };
    f(a, b)
}

fn main() {
    let mut input = vec![];
    env::stdin().read_to_end(&mut input).unwrap();
    let mut code: Vec<u32> = input.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    if code.is_empty() {
        code = vec![0x00b5_0533, 0x0000_8067]; // add a0, a0, a1; ret
    }
    let code = std::hint::black_box(code);
    let first = call(&code, 20, 1);
    let mut code = code;
    code[0] = 0x40b5_0533; // sub a0, a0, a1
    let code = std::hint::black_box(code);
    let second = call(&code, 20, 1);
    env::commit_slice(&[first.to_le_bytes(), second.to_le_bytes()].concat());
}
