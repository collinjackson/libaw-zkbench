#!/usr/bin/env python3
"""The licenses of everything in the released zk-bot programs, GPU build included: python3 licenses.py KIT_DIR (on Debian or Ubuntu)."""
import json, pathlib, subprocess, sys
m = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1", "--features", "cuda"], cwd=sys.argv[1], check=True, capture_output=True).stdout)
nodes, pkgs = {n["id"]: n for n in m["resolve"]["nodes"]}, {p["id"]: p for p in m["packages"]}
seen, todo = set(), [m["resolve"]["root"]]
while todo:
    i = todo.pop()
    if i not in seen:
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] != "dev" for k in d["dep_kinds"])]
pkgs = sorted((pkgs[i] for i in seen), key=lambda p: (p["name"], p["version"]))
texts = {}
print("""zk-bot is MIT OR Apache-2.0. The released programs also contain the packages below, each under its own license.

LGPL-3.0: zk-bot-linux-gpu is linked with the malachite packages through RISC Zero's prover. You may change them and link the program
again: its whole source, with the exact version of every package, is at https://github.com/collinjackson/libaw-zkbench, and
.github/workflows/zk-bot.yml is how it was built. The texts of LGPL-3.0 and GPL-3.0 are at the end.
MPL-2.0: the source of those packages is at https://crates.io, at the version listed here.
NVIDIA CUDA: zk-bot-linux-gpu contains the CUDA 12.9 runtime. This software contains source code provided by NVIDIA Corporation.
""")
for p in pkgs:
    print(f"{p['name']} {p['version']}: {p['license'] or 'see its file'}  {p['repository'] or ''}")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")):
            texts.setdefault(f.read_text(errors="replace").strip(), []).append(f"{p['name']} {p['version']}")
for text, names in texts.items():
    print("\n" + "=" * 100 + "\n" + ", ".join(names) + "\n\n" + text)
for n in ("LGPL-3", "GPL-3", "Apache-2.0", "MPL-2.0"):
    print("\n" + "=" * 100 + f"\n{n}\n\n" + pathlib.Path("/usr/share/common-licenses", n).read_text())
