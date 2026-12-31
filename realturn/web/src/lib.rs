//! The page writes a receipt (bincode) into `buffer(len)` and calls `verify()`. The answer is the
//! journal's length, with the bytes at `journal()`, or 0 if the proof is refused. The page compares
//! the journal with the turn it shows.
use risc0_zkvm::{sha::Digest, Receipt};
use std::cell::RefCell;

const IMAGE_ID: &str = include_str!("../../IMAGE_ID");
thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
    static JOURNAL: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
}

fn image_id() -> Option<Digest> {
    let h = IMAGE_ID.trim();
    let b: Option<Vec<u8>> = (0..64).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect();
    Some(Digest::from(<[u8; 32]>::try_from(b?).ok()?))
}

#[no_mangle]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|b| {
        *b = vec![0; len];
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn verify() -> usize {
    let ok = INPUT.with_borrow(|b| {
        let r: Receipt = bincode::deserialize(b).ok()?;
        r.verify(image_id()?).ok()?;
        Some(r.journal.bytes)
    });
    JOURNAL.with_borrow_mut(|j| {
        *j = ok.unwrap_or_default();
        j.len()
    })
}

#[no_mangle]
pub extern "C" fn journal() -> *const u8 {
    JOURNAL.with_borrow(|j| j.as_ptr())
}
