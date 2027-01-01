//! The commands that talk to Battle Lab, with the bot's key from BATTLELAB_KEY. What leaves this
//! machine: the key, the actions your bot picks, and the proofs. Never the module or the salt.
use crate::{dry, prove, read, salt_of, salted, Res};
use base64::{engine::general_purpose::STANDARD, Engine};
use libaw::awbw::action_to_contract;
use libaw_turn::decide::Player;
use serde_json::{json, Value};
use std::{thread::sleep, time::Duration};

pub struct Site {
    http: ureq::Agent,
    url: String,
    key: String,
}

impl Site {
    pub fn new() -> Res<Site> {
        let key = std::env::var("BATTLELAB_KEY").map_err(|_| "put your bot's key in the environment variable BATTLELAB_KEY. It's from battlelab.tv/bots")?;
        let url = std::env::var("BATTLELAB_URL").unwrap_or("https://battlelab.tv".into());
        // The key is a password: only over TLS, except to this machine.
        if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1:") {
            return Err("BATTLELAB_URL must begin with https://".into());
        }
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).http_status_as_error(false).max_redirects(0).build().into();
        Ok(Site { http, url: format!("{}/playtest/api/bot/v1/proof/", url.trim_end_matches('/')), key: key.trim().to_string() })
    }

    /// A request, sent again while the network or the site fails: each is safe to repeat.
    fn ask(&self, what: &str, body: Option<(&str, &[u8])>) -> Res<Value> {
        let (url, auth) = (format!("{}{what}", self.url), format!("Bearer {}", self.key));
        let mut why = String::new();
        for wait in [0, 1, 2, 4, 8, 15, 30] {
            sleep(Duration::from_secs(wait));
            let r = match body {
                None => self.http.get(&url).header("Authorization", &auth).call(),
                Some((kind, b)) => self.http.post(&url).header("Authorization", &auth).header("Content-Type", kind).send(b),
            };
            match r {
                Err(e) => why = e.to_string(),
                Ok(mut r) => {
                    let status = r.status().as_u16();
                    let v: Value = r.body_mut().with_config().limit(8 << 20).read_json().unwrap_or(Value::Null);
                    let said = v["error"]["message"].as_str().map_or(format!("the site answered {status}"), String::from);
                    match status {
                        200 => return Ok(v),
                        429 if v["error"]["code"] != "slow_down" => return Err(said),
                        429 | 500.. => why = said,
                        _ => return Err(said),
                    }
                }
            }
        }
        Err(why)
    }
    fn post(&self, what: &str, body: &Value) -> Res<Value> {
        self.ask(what, Some(("application/json", body.to_string().as_bytes())))
    }
    fn games(&self) -> Res<Vec<Value>> {
        Ok(self.ask("games", None)?["games"].as_array().cloned().unwrap_or_default())
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("?")
}

/// The drawn turns of a game that still need a proof.
fn owed(g: &Value) -> Vec<u64> {
    g["turns"].as_array().into_iter().flatten().filter(|t| t["drawn"] == true && t["proven"] != true).filter_map(|t| t["turn"].as_u64()).collect()
}

pub fn play(module: &str, anyway: bool) -> Res<()> {
    let site = Site::new()?;
    let wasm = read(module)?;
    let mut bot = Player::new(&wasm)?;
    // With the file's commitment, so that no game begins with a bot that isn't the one entered.
    let begin = if anyway { "game".into() } else { format!("game?commitment={}", salted(&salt_of(module)?, &wasm)) };
    let mut s = site.post(&begin, &json!({}))?;
    println!("game {} against {}, seat {}", text(&s["game"]), s["opponent"].as_str().unwrap_or("Greedy"), text(&s["seat"]));
    if let Some(h) = s["secret_sha256"].as_str() {
        println!("SHA-256 of our half of the dice: {h}");
    }
    let (mut day, mut waited) = (Value::Null, 0);
    loop {
        match s["state"].as_str() {
            Some("waiting") => {
                if waited == 0 {
                    println!("waiting for drand round {}, which goes into the dice", s["round"]);
                }
                waited += 1;
                if waited > 120 {
                    return Err("the dice didn't come. Run the same command later".into());
                }
                sleep(Duration::from_secs(2));
                s = site.ask("seat", None)?;
            }
            Some("playing") => {
                if s["day"] != day {
                    day = s["day"].clone();
                    println!("day {day}");
                }
                let view = STANDARD.decode(text(&s["view"])).map_err(|e| e.to_string())?;
                // None if the bot crashed, ran out of fuel or picked nothing legal: the end of its turn, as in the proof.
                let action = bot.decide(&view).map_err(|e| eprintln!("zk-bot: your bot gave no action: {e}")).ok().map(|a| action_to_contract(&a));
                s = site.post("seat", &json!({"game": s["game"], "n": s["n"], "action": action}))?;
            }
            Some("over") => break,
            _ => return Err("the game is gone. See it with: zk-bot games".into()),
        }
    }
    println!("{} ({}) after {} turns of yours. Record: {}", text(&s["result"]), text(&s["why"]), s["turns"].as_array().map_or(0, Vec::len), text(&s["record"]));
    if s["result"] == "loss" {
        println!("A loss counts at once. Nothing to prove.");
        return Ok(());
    }
    println!("drawing the turns to prove");
    for _ in 0..40 {
        sleep(Duration::from_secs(3));
        if let Some(g) = site.games()?.into_iter().find(|g| g["game"] == s["game"] && g["state"] != "drawing") {
            return Ok(show(&g));
        }
    }
    println!("not drawn yet. See them later with: zk-bot games");
    Ok(())
}

fn show(g: &Value) {
    let (turns, owed) = (g["turns"].as_array().cloned().unwrap_or_default(), owed(g));
    let proven = turns.iter().filter(|t| t["proven"] == true).count();
    println!("{}: {}, {proven} of {} turns proven", text(&g["game"]), text(&g["result"]), turns.len());
    if g["missed"] == true {
        println!("  counted as a loss: its drawn turns weren't proven in time");
    }
    if g["state"] == "due" {
        let left = (g["due"].as_f64().unwrap_or(0.0) / 1000.0 - std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())) / 3600.0;
        println!("  to prove within {:.1} hours: turns {owed:?}", left.max(0.0));
    }
}

pub fn games() -> Res<()> {
    Site::new()?.games()?.iter().for_each(show);
    Ok(())
}

/// Saves the turns to prove as files, here or for another machine.
pub fn turns(pick: Option<(&str, &str)>) -> Res<Vec<String>> {
    let site = Site::new()?;
    let list = match pick {
        Some((g, k)) => vec![(g.to_string(), k.to_string())],
        None => site.games()?.iter().filter(|g| g["state"] == "due").flat_map(|g| owed(g).into_iter().map(|k| (text(&g["game"]).to_string(), k.to_string())).collect::<Vec<_>>()).collect(),
    };
    let mut out = vec![];
    for (g, k) in list {
        // They go into a file name, and they come from the site.
        if !g.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || !k.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("a bad game or turn: {g} {k}"));
        }
        let t = site.ask(&format!("turn?game={g}&turn={k}"), None)?;
        let path = format!("{g}-turn-{k}.json");
        std::fs::write(&path, t.to_string()).map_err(|e| format!("{path}: {e}"))?;
        println!("{path}");
        out.push(path);
    }
    if out.is_empty() {
        println!("nothing to prove");
    }
    Ok(out)
}

pub fn send(turn: &str, proof: &str) -> Res<()> {
    let t: Value = serde_json::from_slice(&read(turn)?).map_err(|e| format!("{turn}: {e}"))?;
    let (Some(g), Some(k)) = (t["game"].as_str(), t["turn"].as_u64()) else { return Err(format!("{turn} isn't a turn of a game. Upload a qualifying turn's proof at battlelab.tv/bots")) };
    let g = Site::new()?.ask(&format!("proof?game={g}&turn={k}"), Some(("application/octet-stream", &read(proof)?)))?;
    println!("accepted: turn {k}");
    show(&g);
    Ok(())
}

/// Every turn that is due: fetched, proven and sent.
pub fn prove_all(module: &str, small: bool) -> Res<()> {
    if !cfg!(feature = "prove") {
        return Err("this build can't prove. Build it with --features cuda on a machine with an NVIDIA GPU, or save the turns with: zk-bot turns".into());
    }
    for t in turns(None)? {
        let p = t.replace(".json", ".proof");
        prove(module, &t, &p, small, false)?;
        send(&t, &p)?;
    }
    Ok(())
}

/// Plays every turn that is due without proving it, and guesses the times.
pub fn try_all(module: &str) -> Res<()> {
    turns(None)?.iter().try_for_each(|t| dry(module, t, false).map(|_| ()))
}
