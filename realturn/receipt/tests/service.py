#!/usr/bin/env python3
"""proof-check as the relay meets it: sizes, bad requests, a stalled client. python3 service.py PROOF_CHECK"""
import base64, hashlib, http.client, json, os, socket, subprocess, sys, time
from pathlib import Path

F = Path(__file__).parent / "files"
t = json.loads((F / "turn.json").read_text())
expect = {"commitment": t["commitment"], "position": hashlib.sha256(base64.b64decode(t["position"])).hexdigest(), "dice": t["dice"], "seat": t["seat"], "day": t["day"], "qualify": True}
proof = (F / "turn.proof").read_bytes()
s = socket.socket(); s.bind(("127.0.0.1", 0)); PORT = s.getsockname()[1]; s.close()
run = subprocess.Popen([sys.argv[1]], env={"PORT": str(PORT)}, stdout=subprocess.DEVNULL)


def ask(body=b"", headers=None, method="POST", path="/check"):
    c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=20)
    try:
        c.request(method, path, body, headers or {})
        r = c.getresponse()
        return r.status, json.loads(r.read())
    finally:
        c.close()


try:
    for _ in range(100):
        try:
            print(ask(method="GET", path="/")); break
        except OSError:
            time.sleep(0.05)
    X = {"X-Expect": json.dumps(expect)}
    began = time.time()
    st, d = ask(proof, X)
    assert st == 200 and d["ok"] and len(d["journal"]["actions"]) > 1, d
    print(f"passed in {1000 * (time.time() - began):.0f} ms")
    long = json.dumps(expect).encode()
    assert ask(long + proof, {"X-Expect-Bytes": str(len(long))})[1]["ok"]
    assert ask(b"\0" * (513 << 10), X)[1]["code"] == "too_big"
    assert ask(b"\0" * (30 << 20), X)[1]["code"] == "too_big"
    assert ask(b"", X)[1]["code"] == "not_a_receipt"
    for h in ({}, {"X-Expect": "{"}, {"X-Expect": "{}"}, {"X-Expect": json.dumps({**expect, "extra": 1})}, {"X-Expect": json.dumps({**expect, "seat": -1})},
              {"X-Expect-Bytes": "-1"}, {"X-Expect-Bytes": "99999999"}):
        assert ask(proof, h)[0] == 400, h
    assert ask(path="/x")[0] == 404 and ask(method="GET", path="/check")[0] == 404
    # A client that says it will send a proof and doesn't.
    c = socket.create_connection(("127.0.0.1", PORT))
    c.sendall(f"POST /check HTTP/1.1\r\nHost: x\r\nX-Expect: {json.dumps(expect)}\r\nContent-Length: 1000\r\n\r\nabc".encode())
    time.sleep(0.2); c.close()
    assert ask(proof, X)[1]["ok"] and run.poll() is None
    print("ok")
finally:
    run.kill()
