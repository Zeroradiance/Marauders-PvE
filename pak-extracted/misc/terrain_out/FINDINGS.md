# Terrain .ubulk investigation — findings (2026-12-18)

Two landscape `.ubulk` files in `Content/Maps/Raids/`:

| file | size | factorisation |
|---|---|---|
| `MoonBase_01.ubulk`   | 4,259,840 B | 65,536 + 4,194,304 (= 128×128×4 + 1024×1024×4) |
| `Rebel_Base_01.ubulk` |   327,680 B | 65,536 + 262,144   (= 128×128×4 + 512×512×1)   |

Both maps are genuine UE4 landscapes (the `.umap` imports `/Script/Landscape`,
references `Heightmap`/`HeightmapScaleBias` properties and per-map
`*_sharedassets/*_LayerInfo` landscape layer assets).

## What was tried (all negative)

Renders were produced under every plausible interpretation and checked with the
local vision model (Strata Qwen4-35B). **None produced recognisable terrain**
(continuous hills/valleys/ridges/craters):

- BGRA8 at row strides 1024 / 2048 / 4096 B, each of R/G/B/A channels
- 16-bit (`i16` LE) at strides 1022 / 2041 / 2048 / 2049 samples
- UE4 16-bit heightmap packing (G=hi, B=lo and R=hi, B=lo)
- 64 KB header + 1024×1024 BGRA block (the size factorisation above)
- single-channel (R8) at widths 256 / 320 / 512 / 640

Evidence renders are in `renders/` (`moon_contact.png`, `moon_hm_contact.png`,
`rebel_contact.png` + the individual panels).

## Statistical characterisation

- **MoonBase_01**: entropy 3.24 bits/B; 47% `0x00`, 24% `0x80`, 6% `0xff`;
  tail is all zeros; data concentrated in `[131072, 3854336)`. 4-byte records
  are dominated by `80008080` (23.7%), `00000000` (22.8%), `0000ff00` (11.5%).
  2-D smoothness is present (mean |Δ| ≈ 1.3–3 horizontal, 3–10 vertical) but
  never resolves into a coherent landform at any grid.
- **Rebel_Base_01**: entropy 5.16 bits/B; 97% non-zero; a repeating
  `80 00 80 80` filler unit with scattered denser regions (~110–168 K,
  ~225–242 K, ~290–307 K). Dominant record `80568280`. Reads like a sparse
  heightfield with a "flat" sentinel, not a dense heightmap.

## Bulk-data ownership (negative)

`ue4parse --bulkdata-scan` byte-scans both `.uexp` files for
`FByteBulkData` headers (`BULKDATA_PayloadInSeperateFile`). MoonBase produced
676,447 candidate hits, Rebel 500,775 — but **zero genuine owners**: the
81 "exact size" hits all land on `LandscapeMaterialInstanceConstant` /
`FoliageInstancedStaticMeshComponent` exports with bogus flags (`0xffffffff`)
and implausible element counts. No `Texture2D` export claims the `.ubulk`.
This reproduces and extends the six negative paths already recorded in
`PAK_WORK_STATUS.md` §5.1 (`ubulk-accounting.md` F3).

## Related structure found: NXS collision chunks (in the .uexp, NOT the .ubulk)

Both `.uexp` files contain a custom `NXS\x01` serialisation:

- MoonBase: 2,322 NXS blocks (CVXM ×1538, CLHL ×1538, CVHL ×1538, MESH ×763)
- Rebel:      398 NXS blocks (CVXM ×182,  CLHL ×182,  CVHL ×182,  MESH ×95)

Each ~1.5 KB block is `NXS\x01` → `CVXM` (u32=13) → `ICE\x01` → `CLHL`
(u32=8) → `ICE\x01` → `CVHL` (u32=8) → payload. The CLHL/CVHL payloads carry
**f32 height values** (e.g. `00 00 c8 42` = 100.0). These are collision
height/volume data, distinct from the visual landscape heightmap.

## Conclusion

The two terrain `.ubulk` files are a **custom game format**, not a standard
UE4 heightmap texture. No pak-side decode path exists; decoding requires
disassembling the exe-side landscape/terrain loading code (the next phase per
`PAK_WORK_STATUS.md` §13). The NXS collision chunks in the `.uexp` are a
related, separately-decodeable structure and are documented above.