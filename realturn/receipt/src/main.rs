//! proof-check: turn_receipt::check over HTTP, for Battle Lab's relay. It holds no secret, keeps
//! nothing and calls nobody, so a receipt that broke it would gain nothing.
//!
//!   GET  /          {"program": ID}
//!   POST /check     the receipt's bytes, and what it must show as JSON in the header `x-expect`
//!                   (for a long one, `x-expect-bytes: N` says the body starts with N bytes of it)
//!       -> {"ok": true, "program", "journal"} | {"ok": false, "code", "program"}
//!   400: the request itself is wrong, which is the relay's fault, not the author's.
use std::io::Read;
use tiny_http::{Header, Method, Response, Server};
use turn_receipt::{check, Expect, Refusal, MAX_BYTES, PROGRAM};

const MAX_EXPECT: usize = 256 << 10;

fn main() {
    let port = std::env::var("PORT").unwrap_or("8080".into());
    let server = Server::http(format!("0.0.0.0:{port}")).unwrap();
    println!("proof-check for program {} on port {port}", PROGRAM.trim());
    for mut r in server.incoming_requests() {
        let path = r.url().split('?').next().unwrap_or("").to_string();
        let (status, body) = match (r.method().clone(), path.as_str()) {
            (Method::Get, "/") => (200, serde_json::json!({"program": PROGRAM.trim()})),
            (Method::Post, "/check") => answer(&mut r),
            _ => (404, serde_json::json!({"error": "not found"})),
        };
        let json = Header::from_bytes("content-type", "application/json").unwrap();
        let _ = r.respond(Response::from_string(body.to_string()).with_status_code(status).with_header(json));
    }
}

fn header(r: &tiny_http::Request, name: &str) -> Option<String> {
    r.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn answer(r: &mut tiny_http::Request) -> (u16, serde_json::Value) {
    let bad = |why: &str| (400, serde_json::json!({"error": why}));
    let first: usize = match header(r, "x-expect-bytes").map(|n| n.parse()) {
        None => 0,
        Some(Ok(n)) if n <= MAX_EXPECT => n,
        _ => return bad("x-expect-bytes"),
    };
    let short = header(r, "x-expect");
    let mut b = vec![];
    if r.as_reader().take((first + MAX_BYTES + 1) as u64).read_to_end(&mut b).is_err() || b.len() < first {
        return bad("body");
    }
    let expect = match &short {
        Some(s) if first == 0 => serde_json::from_str::<Expect>(s),
        _ => serde_json::from_slice(&b[..first]),
    };
    let Ok(expect) = expect else { return bad("x-expect") };
    // A panic in the parser is a refusal, not an outage.
    let t = std::time::Instant::now();
    let v = std::panic::catch_unwind(|| check(&b[first..], &expect)).unwrap_or(Err(Refusal::NotAReceipt));
    println!("{} bytes, {:.0} ms: {}", b.len() - first, t.elapsed().as_secs_f64() * 1e3, v.as_ref().map_or_else(|e| format!("{e:?}"), |_| "ok".into()));
    match v {
        Ok(j) => (200, serde_json::json!({"ok": true, "program": PROGRAM.trim(), "journal": j})),
        Err(code) => (200, serde_json::json!({"ok": false, "program": PROGRAM.trim(), "code": code})),
    }
}
