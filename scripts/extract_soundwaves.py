#!/usr/bin/env python3
"""Extract every SoundWave's Opus-in-Ogg audio from the cooked Marauders pak.

Trailing-region layout (verified 2026-12-18 against all SoundWave exports):

    [header][OggS ... Opus-in-Ogg stream (size_field bytes)][small pad]

  * header is normally 40 bytes (OggS at 40, size i32 duplicated at 24/28);
    a 60-byte variant exists (OggS at 60, size duplicated at 44/48)
  * size field located generically: first i32 in the header whose value
    leaves <= 64 pad bytes before the end of the trailing region
  * trailing pad (8-16 bytes) is noise, not audio

Payload offsets: payloads_out_v2/payloads.jsonl tiles each package's .uexp
export-by-export (cumulative serial_size). Audio for export i starts at

    uexp[sum(serial_size of exports 0..i-1) + consumed + 40]

PERFORMANCE (fixed 2026-12-18): the `start` byte offset is now precomputed in
the parent process (single pass over payloads.jsonl) and carried on each
record. Workers therefore receive only a small record dict — the previous
version re-pickled the entire ~2 GB by_src map on every submit(), which pinned
the parent at 100% CPU and throttled throughput to ~12 files/min.

Outputs (relative to repo root):
  sounds_out/<Content/...>.ogg          one Ogg file per SoundWave export
  sounds_out/manifest.jsonl             per-file metadata + validation status
  sounds_out/summary.json               aggregate counts

Usage: python3 scripts/extract_soundwaves.py [--limit N] [--jobs N]
"""

import argparse
import json
import os
import struct
import sys
from concurrent.futures import ProcessPoolExecutor, as_completed

DEFAULT_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

PKG_TRAILER = b"\xc1\x83\x2a\x9e"
OGG_MAGIC = b"OggS"
MAX_HDR_SCAN = 128  # OggS must appear within the first N trailing bytes
MAX_PAD = 64  # bytes allowed between end of Ogg stream and end of region


def load_and_offset(payloads_path):
    """Parse payloads.jsonl once; return SoundWave records with `start` offset.

    `start` = cumulative serial_size of all exports preceding this export within
    its source package, i.e. the byte offset of the export's payload region in
    the .uexp. Computed here (parent) so workers need no shared state.
    """
    sw = []
    by_src = {}
    with open(payloads_path) as f:
        for line in f:
            r = json.loads(line)
            by_src.setdefault(r["source"], []).append(r)
            if r.get("class") == "/Script/CoreUObject/SoundWave":
                sw.append(r)

    # (source, index) -> record for O(1) annotation
    sw_key = {(r["source"], r["index"]): r for r in sw}
    for src, lst in by_src.items():
        lst.sort(key=lambda x: x["index"])
        cum = 0
        for x in lst:
            key = (src, x["index"])
            rec = sw_key.get(key)
            if rec is not None:
                rec["start"] = cum
            cum += max(x.get("size", 0), 0)
    return sw


def first_page_ok(data):
    """Light Ogg sanity check: first page header parses and is consistent."""
    if len(data) < 27 or data[:4] != OGG_MAGIC:
        return False
    if data[4] != 0:
        return False
    nseg = data[26]
    if len(data) < 27 + nseg:
        return False
    seg_table = data[27 : 27 + nseg]
    body = sum(seg_table)
    if len(data) < 27 + nseg + body:
        return False
    return True


def props_dict(rec):
    out = {}
    for p in rec.get("properties", []):
        if isinstance(p, list) and len(p) == 2:
            out[p[0]] = p[1]
    return out


def process(rec, unpacked, out_dir):
    """Extract one SoundWave. Returns a manifest row (never raises)."""
    row = {
        "source": rec["source"],
        "export": rec["export"],
        "kind": rec.get("kind"),
    }
    props = props_dict(rec)
    row["sample_rate"] = props.get("SampleRate")
    row["num_channels"] = props.get("NumChannels")
    row["duration"] = props.get("Duration")
    row["total_samples"] = props.get("TotalSamples")
    row["looping"] = props.get("bLooping")
    row["compression_quality"] = props.get("CompressionQuality")
    row["sound_group"] = props.get("SoundGroup")
    row["virtualization"] = props.get("VirtualizationMode")

    if rec.get("size", 0) <= 0:
        row["ok"] = False
        row["note"] = "empty export (no serialized data)"
        return row

    try:
        start = rec["start"]
        uexp_path = os.path.join(
            unpacked, rec["source"].replace(".uasset", ".uexp")
        )
        with open(uexp_path, "rb") as f:
            uexp = f.read()
        payload_len = len(uexp) - (len(PKG_TRAILER) if uexp[-4:] == PKG_TRAILER else 0)
        region = uexp[start : start + rec["size"]]
        if len(region) < rec["size"]:
            row["ok"] = False
            row["note"] = f"region truncated: {len(region)}/{rec['size']}"
            return row
        tail = region[rec["consumed"] :]
        if len(tail) < 8:
            row["ok"] = False
            row["note"] = f"trailing too short: {len(tail)}"
            return row
        # Locate the Ogg stream: magic within the first MAX_HDR_SCAN bytes.
        ogg_pos = -1
        for p in range(0, min(MAX_HDR_SCAN, len(tail) - 4)):
            if tail[p : p + 4] == OGG_MAGIC:
                ogg_pos = p
                break
        if ogg_pos < 0:
            row["ok"] = False
            row["note"] = f"no OggS in first {MAX_HDR_SCAN} bytes"
            row["header_hex"] = tail[:MAX_HDR_SCAN].hex()
            return row
        # Locate the size field: first header i32 leaving <= MAX_PAD trailing.
        size_field = -1
        for off in range(0, ogg_pos - 3, 4):
            v = struct.unpack("<i", tail[off : off + 4])[0]
            if 0 < v <= len(tail) - ogg_pos and len(tail) - ogg_pos - v <= MAX_PAD:
                size_field = v
                break
        if size_field < 0:
            row["ok"] = False
            row["note"] = f"no size field for OggS at {ogg_pos} (tail {len(tail)})"
            row["ogg_pos"] = ogg_pos
            return row
        if not first_page_ok(tail[ogg_pos : ogg_pos + size_field]):
            row["ok"] = False
            row["note"] = "first Ogg page inconsistent"
            row["ogg_pos"] = ogg_pos
            return row

        ogg = tail[ogg_pos : ogg_pos + size_field]
        rel_out = rec["source"].replace(".uasset", ".ogg")
        out_path = os.path.join(out_dir, rel_out)
        os.makedirs(os.path.dirname(out_path), exist_ok=True)
        with open(out_path, "wb") as f:
            f.write(ogg)
        row["ok"] = True
        row["out"] = rel_out
        row["ogg_bytes"] = len(ogg)
        row["ogg_pos"] = ogg_pos
        row["pad_bytes"] = len(tail) - ogg_pos - size_field
        return row
    except Exception as e:  # noqa: BLE001 — manifest must record, not crash
        row["ok"] = False
        row["note"] = f"{type(e)}: {e}".replace("<class '", "").replace("'>", "")
        return row


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 4)
    args = ap.parse_args()

    os.makedirs(OUT_DIR, exist_ok=True)
    sw = load_and_offset()
    print(f"SoundWave exports: {len(sw)}", flush=True)
    if args.limit:
        sw = sw[: args.limit]

    rows = []
    done = 0
    with ProcessPoolExecutor(max_workers=args.jobs) as ex:
        futs = {ex.submit(process, r): r for r in sw}
        for fut in as_completed(futs):
            rows.append(fut.result())
            done += 1
            if done % 1000 == 0:
                print(f"  {done}/{len(sw)}", flush=True)

    rows.sort(key=lambda r: (r["source"], r["export"]))
    with open(os.path.join(OUT_DIR, "manifest.jsonl"), "w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")

    ok = [r for r in rows if r["ok"]]
    bad = [r for r in rows if not r["ok"]]
    notes = {}
    for r in bad:
        key = r.get("note", "?").split(":")[0]
        notes[key] = notes.get(key, 0) + 1
    total_bytes = sum(r.get("ogg_bytes", 0) for r in ok)
    summary = {
        "soundwave_exports": len(sw),
        "extracted": len(ok),
        "failed": len(bad),
        "fail_reasons": notes,
        "total_ogg_bytes": total_bytes,
        "total_ogg_mib": round(total_bytes / 1048576, 1),
    }
    with open(os.path.join(OUT_DIR, "summary.json"), "w") as f:
        json.dump(summary, f, indent=1)
    print(json.dumps(summary, indent=1))
    if bad:
        print("first failures:", flush=True)
        for r in bad[:10]:
            print(" ", r["source"], "->", r.get("note"), flush=True)
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())