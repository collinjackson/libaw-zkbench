"""Replaces `unimp` (csrrw x0, cycle, x0), which the compiler puts after code that can't return, with
`ebreak` in the executable sections of a RV64 ELF: Binary Jolt decodes every instruction up front
and has no CSRs. Both end the run as a failure.   patch_unimp.py IN OUT"""
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read())
off, = struct.unpack_from("<Q", b, 0x28)
size, count = struct.unpack_from("<HH", b, 0x3A)
n = 0
for i in range(count):
    _, kind, flags, _, at, length = struct.unpack_from("<IIQQQQ", b, off + i * size)
    if kind == 1 and flags & 4:
        for p in range(at, at + length, 4):
            if b[p:p + 4] == b"\x73\x10\x00\xc0":
                b[p:p + 4] = b"\x73\x00\x10\x00"
                n += 1
open(sys.argv[2], "wb").write(b)
print(n, "replaced")
