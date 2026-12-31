//! The real-turn program (crates/turn/src/real.rs) as a bare RV64IM guest for Binary Jolt.
//! Public input: a u64 length, then real::encode's bytes. Output: SHA-256 of the journal's JSON.
//! The addresses follow from MemoryConfig { max_input_size: 128 KiB, max_output_size: 32,
//! stack_size: 1 MiB, heap_size: 64 MiB } (Jolt's MemoryLayout).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use core::alloc::{GlobalAlloc, Layout};
use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;
use core::fmt::Write;
use core::ptr::{addr_of, null_mut, read_volatile, write_volatile, NonNull};
use linked_list_allocator::Heap;
use sha2::{Digest, Sha256};

const INPUT: usize = 0x7ffc_0000;
/// With `advice` (max_untrusted_advice_size: 128 KiB, max_input_size: 32) the same bytes arrive as
/// advice, which starts where the input did; recursion allows 32 KiB of public input at most.
/// The journal hashes them either way.
const OUTPUT: usize = if cfg!(feature = "advice") { 0x7ffe_0020 } else { 0x7ffe_0000 };
const HEAP_BYTES: usize = 64 << 20;

extern "C" {
    static __stack_top: u8;
}

struct Alloc(UnsafeCell<Heap>);
// SAFETY: one thread, no interrupts.
unsafe impl Sync for Alloc {}
unsafe impl GlobalAlloc for Alloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe { (*self.0.get()).allocate_first_fit(l).map_or(null_mut(), |p| p.as_ptr()) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { (*self.0.get()).deallocate(NonNull::new_unchecked(p), l) }
    }
}
#[global_allocator]
static ALLOC: Alloc = Alloc(UnsafeCell::new(Heap::empty()));

global_asm!(
    ".section .text.start,\"ax\",@progbits",
    ".option norvc",
    ".option norelax",
    ".globl _start",
    ".type _start,@function",
    "_start:",
    "lla sp, __stack_top",
    "andi sp, sp, -16",
    "lla gp, __global_pointer$",
    "call guest_main",
    "ebreak",
    ".size _start, .-_start",
);

fn sha(b: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for x in Sha256::digest(b) {
        let _ = write!(s, "{x:02x}");
    }
    s
}

#[no_mangle]
extern "C" fn guest_main() -> ! {
    // SAFETY: the memory layout above; nothing else uses these regions.
    let input = unsafe {
        (*ALLOC.0.get()).init(((addr_of!(__stack_top) as usize + 15) & !15) as *mut u8, HEAP_BYTES);
        let n = read_volatile(INPUT as *const u64) as usize;
        assert!(n <= (128 << 10) - 8);
        core::slice::from_raw_parts((INPUT + 8) as *const u8, n)
    };
    let d = libaw_turn::real::decode(input).expect("a malformed input");
    let t = libaw_turn::real::play(d.position, d.dice, d.module, d.salt.as_ref(), sha, || 0).unwrap();
    let out = Sha256::digest(serde_json::to_vec(&t.journal).unwrap());
    for (i, w) in out.chunks(8).enumerate() {
        unsafe { write_volatile((OUTPUT + 8 * i) as *mut u64, u64::from_le_bytes(w.try_into().unwrap())) };
    }
    // jolt.success, the successful halt.
    unsafe { asm!(".insn i 0x5B, 3, x0, x0, 0", options(nostack)) };
    stop()
}

fn stop() -> ! {
    loop {
        unsafe { asm!("2: jal zero, 2b", options(nomem, nostack)) };
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { asm!("ebreak", options(nostack)) };
    stop()
}
