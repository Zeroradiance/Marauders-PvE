#!/usr/bin/env python3
"""Decode UserDefinedStruct (UDS) and UserDefinedEnum (UDE) packages from the
unpacked Marauders pak tree.

Both classes store their data as a custom section in the export tail region
(the bytes between `consumed` and `size` of the package's single export, tiled
via payloads_out_v2/payloads.jsonl).

UDS trailing format (cracked 2026-12-17, verified 41/41):

    [12 zero bytes][u32 field count]
    [record section: N records]
    [trailer: u64 0][i32 FLAG][entries...]

  Record (47-byte base, then per-type gap bytes):
    [0:4]   i32 type-name index      ('ObjectProperty', 'FloatProperty', ...)
    [4:8]   i32 0
    [8:12]  i32 field-name index
    [12:16] i32 0
    [16:20] u32 flags (0x00200001 for normal fields; variants 0x00000001 /
            0x00283001 seen on element-descriptor records)
    [20:24] u32 1
    [24:28] u32 size
    [28:36] i64 (normally 5; element records vary)
    [36:38] 00 00
    [38:46] i64 (normally the field's trailer-entry index / 37-ish)
    [46]    u8 0
  Gap bytes after the base, by type:
    Object/Struct/Byte/SoftObject/Enum = 4 (negative i32 import refs)
    Bool = 6, SoftClass/Class = 8, everything else = 0

  Non-field records (NOT counted in the field count, must be skipped):
    - 'UnderlyingType' ByteProperty records following EnumProperty fields
      (enum metadata)
    - element-descriptor records following ArrayProperty fields: they reuse
      the array field's name and carry the array's inner type

  Trailer:
    [u64 0][i32 FLAG]  (FLAG in {0, 24576, 24580, 32768, 57344, 57348}, meaning
    unidentified) then one entry per field:
    [i64 field-name idx][i32 type-name idx][i32 A=0][i32 B value-size]
    [1 pad byte][B bytes value]
    Entry stride is variable (Struct adds +24, Array B unreliable), so the
    next entry head is found by scanning forward for a valid head:
    i64 -> valid non-Property name AND i32 -> valid Property type.

UDE trailing format (verified prior session):
    [i32 0][i32 k+1 total values][i64 zero-enumerator name idx][i64 0]
    [k x (i64 name idx, i64 value)][i8 1]
    total length = 24 + 16*(k) + 1 where k = total-1.

Usage:
    python3 scripts/decode_userdefined.py [--root ROOT] [--out OUT] [--regen-names]

  --root        repo root (default: parent of scripts/)
  --out         output dir (default: <root>/userdefined_out)
  --regen-names re-run ue4parse --names for every package into <out>/names/
"""
import argparse
import json
import os
import re
import struct
import subprocess
import sys
from collections import defaultdict

GAP = {
    'ObjectProperty': 4, 'StructProperty': 4, 'ByteProperty': 4,
    'SoftObjectProperty': 4, 'EnumProperty': 4,
    'BoolProperty': 6,
    'SoftClassProperty': 8, 'ClassProperty': 8,
}
DEFAULT_GAP = 0
NAME_LINE = re.compile(r'\s*\[\s*(\d+)\]\s+(.*)')


def load_names(names_dir, stem):
    path = os.path.join(names_dir, stem + '.txt')
    names = []
    with open(path) as f:
        for line in f:
            m = NAME_LINE.match(line)
            if m:
                names.append(m.group(2).strip())
    return names


def regen_names(ue4parse_bin, unpacked_root, src, names_dir):
    env = {k: v for k, v in os.environ.items()
           if k not in ('LD_LIBRARY_PATH', 'PYTHONHOME', 'PYTHONPATH')}
    uasset = os.path.join(unpacked_root, src)
    out = subprocess.run([ue4parse_bin, uasset, '--names'],
                         capture_output=True, text=True, env=env)
    if out.returncode != 0:
        raise RuntimeError(f'ue4parse failed for {src}: {out.stderr[:200]}')
    stem = os.path.splitext(os.path.basename(src))[0]
    with open(os.path.join(names_dir, stem + '.txt'), 'w') as f:
        f.write(out.stdout)


def relaxed_rec(t, o, names):
    """Record-start detector. Returns (type_idx, name_idx) or None."""
    if o + 47 > len(t):
        return None
    ti = struct.unpack('<i', t[o:o + 4])[0]
    ni = struct.unpack('<i', t[o + 8:o + 12])[0]
    if not (0 <= ti < len(names) and 0 <= ni < len(names)):
        return None
    if not names[ti].endswith('Property') or names[ni].endswith('Property'):
        return None
    if struct.unpack('<i', t[o + 4:o + 8])[0] != 0:
        return None
    if struct.unpack('<i', t[o + 12:o + 16])[0] != 0:
        return None
    if struct.unpack('<I', t[o + 20:o + 24])[0] != 1:
        return None
    if t[o + 46] != 0:
        return None
    return (ti, ni)


def is_entry_head(tr, head, names):
    if head + 12 > len(tr):
        return False
    ni = struct.unpack('<q', tr[head:head + 8])[0]
    ti = struct.unpack('<i', tr[head + 8:head + 12])[0]
    return (0 <= ni < len(names) and 0 <= ti < len(names)
            and names[ti].endswith('Property')
            and not names[ni].endswith('Property'))


def decode_default(tname, B, val, bool_byte=None):
    if tname == 'IntProperty' and B == 4:
        return {'kind': 'int', 'value': struct.unpack('<i', val)[0]}
    if tname == 'FloatProperty' and B == 4:
        return {'kind': 'float', 'value': struct.unpack('<f', val)[0]}
    if tname == 'BoolProperty':
        b = val[0] if len(val) == 1 else bool_byte
        if b is not None:
            return {'kind': 'bool', 'value': bool(b)}
    if tname == 'EnumProperty' and B == 4:
        return {'kind': 'enum_value', 'value': struct.unpack('<i', val)[0]}
    if B == 4:
        return {'kind': 'ref', 'value': struct.unpack('<i', val)[0]}
    return {'kind': 'hex', 'value': val.hex()}


def parse_trailer(tr, names, want):
    """Parse trailer entries starting after the 12-byte header.
    Returns (flag, entries, complete)."""
    if len(tr) < 12 or struct.unpack('<Q', tr[0:8])[0] != 0:
        return None
    flag = struct.unpack('<i', tr[8:12])[0]
    entries = []
    head = 12
    while head + 25 <= len(tr) and is_entry_head(tr, head, names):
        ni = struct.unpack('<q', tr[head:head + 8])[0]
        ti = struct.unpack('<i', tr[head + 8:head + 12])[0]
        A = struct.unpack('<I', tr[head + 12:head + 16])[0]
        B = struct.unpack('<I', tr[head + 16:head + 20])[0]
        val = tr[head + 25:head + 25 + B]
        truncated = head + 25 + B > len(tr)
        bool_byte = tr[head + 24] if B == 0 else None
        entries.append({
            'name': names[ni], 'type': names[ti], 'A': A, 'B': B,
            'value': decode_default(names[ti], B, val, bool_byte),
            'truncated': truncated,
        })
        if truncated:
            break
        nx = head + 25 + B
        while nx + 12 <= len(tr) and not is_entry_head(tr, nx, names):
            nx += 1
        if nx + 12 > len(tr):
            break
        head = nx
    return flag, entries, len(entries) == want


def decode_uds(src, t, names):
    """Decode one UserDefinedStruct package. Returns dict or raises."""
    if len(t) < 16 or struct.unpack('<Q', t[0:8])[0] != 0:
        raise ValueError('tail head not zero')
    count = struct.unpack('<I', t[12:16])[0]
    o = 16
    fields = 0
    array_names = set()
    field_recs = []
    while fields < count:
        r = relaxed_rec(t, o, names)
        if r is None:
            found = None
            for cand in range(o + 1, min(o + 4097, len(t) - 46)):
                if relaxed_rec(t, cand, names):
                    found = cand
                    break
            if found is None:
                raise ValueError(f'no record at/after {o}, walked {fields}/{count}')
            o = found
            continue
        ti, ni = r
        tname, fname = names[ti], names[ni]
        size = struct.unpack('<I', t[o + 24:o + 28])[0]
        gap = GAP.get(tname, DEFAULT_GAP)
        if tname == 'ByteProperty' and fname == 'UnderlyingType':
            o += 47 + gap
            continue
        if fname in array_names:
            o += 47 + gap
            continue
        if tname == 'ArrayProperty':
            array_names.add(fname)
        fields += 1
        field_recs.append({'offset': o, 'type': tname, 'name': fname, 'size': size})
        o += 47 + gap
    # skip trailing element/UnderlyingType records after the last field
    while True:
        r = relaxed_rec(t, o, names)
        if r is None:
            break
        ti, ni = r
        tname, fname = names[ti], names[ni]
        if (tname == 'ByteProperty' and fname == 'UnderlyingType') or fname in array_names:
            o += 47 + GAP.get(tname, DEFAULT_GAP)
            continue
        break
    # trailer: expect at o, else scan forward for a parseable one
    result = parse_trailer(t[o:], names, count) if o + 12 <= len(t) else None
    trailer_off = o
    if result is None or not result[2]:
        found = None
        for cand in range(o + 1, len(t) - 12):
            if struct.unpack('<Q', t[cand:cand + 8])[0] != 0:
                continue
            res = parse_trailer(t[cand:], names, count)
            if res and res[2]:
                found = (cand, res)
                break
        if found is None:
            raise ValueError(f'trailer not found after records (o={o}, {fields}/{count} fields)')
        trailer_off, result = found
    flag, entries, complete = result
    for fr, ent in zip(field_recs, entries):
        fr['default'] = ent['value']
        fr['entry_B'] = ent['B']
        fr['entry_truncated'] = ent['truncated']
    return {
        'package': src,
        'name': os.path.splitext(os.path.basename(src))[0],
        'field_count': count,
        'trailer_offset': trailer_off,
        'trailer_flag': flag,
        'fields': field_recs,
        'entries_complete': complete,
    }


def decode_ude(src, t, names):
    """Decode one UserDefinedEnum package."""
    if len(t) < 25:
        raise ValueError('tail too short')
    if struct.unpack('<I', t[0:4])[0] != 0:
        raise ValueError('UDE head not zero')
    total = struct.unpack('<I', t[4:8])[0]
    if total < 1:
        raise ValueError(f'bad value count {total}')
    expected = 24 + 16 * (total - 1) + 1
    if len(t) != expected:
        raise ValueError(f'tail len {len(t)} != expected {expected} (total={total})')
    zero_name = struct.unpack('<q', t[8:16])[0]
    zero_val = struct.unpack('<q', t[16:24])[0]
    if zero_val != 0:
        raise ValueError(f'zero-enumerator value {zero_val} != 0')
    if t[-1] != 1:
        raise ValueError('UDE trailing byte != 1')
    values = []
    o = 24
    for _ in range(total - 1):
        ni = struct.unpack('<q', t[o:o + 8])[0]
        v = struct.unpack('<q', t[o + 8:o + 16])[0]
        if not (0 <= ni < len(names)):
            raise ValueError(f'bad name idx {ni} at {o}')
        values.append({'name': names[ni], 'value': v})
        o += 16
    return {
        'package': src,
        'name': os.path.splitext(os.path.basename(src))[0],
        'value_count': total,
        'zero_enumerator': names[zero_name] if 0 <= zero_name < len(names) else str(zero_name),
        'values': values,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--root', default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    ap.add_argument('--out', default=None)
    ap.add_argument('--regen-names', action='store_true',
                    help='re-run ue4parse --names for every UDS/UDE package')
    args = ap.parse_args()
    root = args.root
    out = args.out or os.path.join(root, 'userdefined_out')
    names_dir = os.path.join(out, 'names')
    payloads_path = os.path.join(root, 'payloads_out_v2', 'payloads.jsonl')
    unpacked_root = os.path.join(root, 'pak-test', 'unpacked', 'RaidGame')
    ue4parse_bin = os.path.join(root, 'ue4parse', 'target', 'release', 'ue4parse')

    by_src = defaultdict(list)
    with open(payloads_path) as f:
        for line in f:
            r = json.loads(line)
            c = r.get('class', '')
            if 'UserDefinedStruct' in c or 'UserDefinedEnum' in c:
                by_src[r['source']].append(r)

    uds_srcs = sorted(s for s in by_src
                      if any('UserDefinedStruct' in r['class'] for r in by_src[s]))
    ude_srcs = sorted(s for s in by_src
                      if any('UserDefinedEnum' in r['class'] for r in by_src[s]))

    if args.regen_names:
        os.makedirs(names_dir, exist_ok=True)
        for src in uds_srcs + ude_srcs:
            regen_names(ue4parse_bin, unpacked_root, src, names_dir)
        print(f'regenerated names for {len(uds_srcs) + len(ude_srcs)} packages')

    os.makedirs(out, exist_ok=True)
    structs_path = os.path.join(out, 'structs.jsonl')
    enums_path = os.path.join(out, 'enums.jsonl')
    uds_ok = uds_fail = ude_ok = ude_fail = 0
    field_total = 0
    uds_results, ude_results = [], []
    failures = []

    for src in uds_srcs + ude_srcs:
        stem = os.path.splitext(os.path.basename(src))[0]
        is_uds = any('UserDefinedStruct' in r['class'] for r in by_src[src])
        try:
            names = load_names(names_dir, stem)
            rs = sorted(by_src[src], key=lambda x: x['index'])
            rec = [r for r in rs if ('UserDefinedStruct' if is_uds else 'UserDefinedEnum')
                   in r['class']][0]
            start = sum(max(x.get('size', 0), 0) for x in rs if x['index'] < rec['index'])
            uexp = open(os.path.join(unpacked_root, src.replace('.uasset', '.uexp')), 'rb').read()
            t = uexp[start + rec['consumed']:start + rec['size']]
            if is_uds:
                res = decode_uds(src, t, names)
                uds_results.append(res)
                uds_ok += 1
                field_total += res['field_count']
            else:
                res = decode_ude(src, t, names)
                ude_results.append(res)
                ude_ok += 1
        except Exception as e:
            failures.append((src, str(e)))
            if is_uds:
                uds_fail += 1
            else:
                ude_fail += 1

    with open(structs_path, 'w') as f:
        for r in uds_results:
            f.write(json.dumps(r) + '\n')
    with open(enums_path, 'w') as f:
        for r in ude_results:
            f.write(json.dumps(r) + '\n')

    summary = {
        'uds_packages': len(uds_srcs), 'uds_ok': uds_ok, 'uds_fail': uds_fail,
        'ude_packages': len(ude_srcs), 'ude_ok': ude_ok, 'ude_fail': ude_fail,
        'uds_field_total': field_total,
        'ude_value_total': sum(r['value_count'] for r in ude_results),
        'failures': [{'package': s, 'error': e} for s, e in failures],
    }
    with open(os.path.join(out, 'summary.json'), 'w') as f:
        json.dump(summary, f, indent=2)

    print(f'UDS: {uds_ok}/{len(uds_srcs)} ok ({field_total} fields)')
    print(f'UDE: {ude_ok}/{len(ude_srcs)} ok '
          f'({sum(r["value_count"] for r in ude_results)} values)')
    for s, e in failures:
        print(f'FAIL: {s}: {e}')
    print(f'wrote {structs_path}, {enums_path}, summary.json')
    return 0 if not failures else 1


if __name__ == '__main__':
    sys.exit(main())