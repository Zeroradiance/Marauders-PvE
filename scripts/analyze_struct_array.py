#!/usr/bin/env python3
"""Analyze struct-array property bytes from a UE4PARSE_HEX trace dump.

Parses `[hex] 'name' (type) = bytes|ascii|` lines emitted by ue4parse and
tests structural interpretations of the payloads (element widths, faction
enum positions). Diagnostic only — not part of the parser.
"""
import re
import sys

HEX_LINE = re.compile(r"\[hex\]\s+'([^']+)' \(([^)]+)\) = ([0-9a-f ]+)\|")


def load(path, props):
    out = {p: [] for p in props}
    with open(path) as f:
        for line in f:
            m = HEX_LINE.match(line)
            if m and m.group(1) in out:
                data = bytes.fromhex(m.group(3).strip().replace(" ", ""))
                out[m.group(1)].append(data)
    return out


def i32s(b):
    return [int.from_bytes(b[o:o + 4], "little") for o in range(0, len(b) - 3, 4)]


def hexdump(b, base=0):
    for o in range(0, len(b), 16):
        chunk = b[o:o + 16]
        hx = " ".join(f"{x:02x}" for x in chunk)
        asc = "".join(chr(x) if 32 <= x < 127 else "." for x in chunk)
        print(f"    {base + o:04x}  {hx:<47}  {asc}")


def parse_tag(r, i, names_by_hash, depth=0):
    """Attempt a UE4.26 FPropertyTag parse at offset i; return (name, type, size, new_i) or None."""
    if i + 4 > len(r):
        return None
    ln = int.from_bytes(r[i:i + 4], "little", signed=True)
    if ln == 0:
        return ("None", "None", 0, i + 4)  # terminator candidate
    if not (0 < ln < 200):
        return None
    s = r[i + 4:i + 4 + ln]
    if len(s) != ln or b"\x00" not in s or s[-1] != 0:
        return None
    try:
        name = s[:-1].decode("ascii")
    except UnicodeDecodeError:
        return None
    j = i + 4 + ln
    if j + 4 > len(r):
        return None
    _hash = int.from_bytes(r[j:j + 4], "little")
    j += 4
    if j + 4 > len(r):
        return None
    ptype = r[j:j + 4].decode("latin-1")
    return (name, ptype, None, j + 4)


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/dtcm.trace"
    props = {"RequiredFactionLevels", "FactionLevelRewards"}
    data = load(path, props)
    for name, blobs in data.items():
        print(f"=== {name}: {len(blobs)} rows")
        for i, b in enumerate(blobs[:2]):
            print(f"  row {i}: len={len(b)}")
            hexdump(b)
            print("    i32s :", i32s(b))
        # faction enum values seen elsewhere in this table: 132/134/135 (0x84/0x86/0x87)
        if blobs:
            b = blobs[0]
            hits = []
            for off in range(0, len(b) - 3):
                v = int.from_bytes(b[off:off + 4], "little")
                if v in (0x84, 0x86, 0x87):
                    hits.append((off, v))
            print("    faction-candidate i32 hits (off,val):", hits)
            # element-width divisibility after a leading i32 count
            rest = len(b) - 4
            for w in (4, 8, 12, 16, 20, 24, 32):
                if rest % w == 0:
                    print(f"    ({len(b)}-4)/{w} = {rest // w}")


if __name__ == "__main__":
    main()