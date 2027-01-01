//! What the proven program must output for a turn request, run natively.
//!   journal REQUEST.json MODULE.wasm SALT_HEX [INPUT.bin]
//! Prints the journal, byte for byte; INPUT.bin: the program's input.
use libaw_turn::real::{encode, play, Dice};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[0]).unwrap()).unwrap();
    let position = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, r["position"].as_str().unwrap()).unwrap();
    let dice = Dice::from_state(r["dice"].as_str().unwrap()).expect("the dice");
    let salt: [u8; 32] = (0..32).map(|i| u8::from_str_radix(&a[2][2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<_>>().try_into().unwrap();
    let module = std::fs::read(&a[1]).unwrap();
    if let Some(f) = a.get(3) {
        std::fs::write(f, encode(&position, &dice, &module, Some(&salt))).unwrap();
    }
    print!("{}", serde_json::to_string(&play(&position, dice, &module, Some(&salt), realturn::sha, || 0).unwrap().journal).unwrap());
}
