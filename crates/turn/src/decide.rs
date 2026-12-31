//! One decision of a bot from its view alone: what an author's machine works out during a game.
//! The proven program (`real`) makes each decision the same way, in the same interpreter with the
//! same fuel, so a turn played with this is one that can be proven.
use crate::real::FUEL_PER_ACTION;
use crate::Bot;
use alloc::string::{String, ToString};
use libaw::actions::Action;
use libaw::state::State;

pub struct Player(Bot);

impl Player {
    pub fn new(module: &[u8]) -> Result<Player, String> {
        Ok(Player(Bot::new(module, FUEL_PER_ACTION, || 0)?))
    }

    /// The action for a seat's view (libaw's `State` in postcard, the ABI's `VIEW`), or why the
    /// bot gave none, which ends its turn and is a strike.
    pub fn decide(&mut self, view: &[u8]) -> Result<Action, String> {
        let v: State = postcard::from_bytes(view).map_err(|e| e.to_string())?;
        let legal = arena_abi::legal(&v);
        self.0.act(v, legal).0?.ok_or("a pick outside the legal list".to_string())
    }
}
