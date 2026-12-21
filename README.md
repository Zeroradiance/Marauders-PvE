# Marauders self-host backend — nakama-lite (Rust)

The Rust backend for the **Marauders** self-host / PvE project: a drop-in replacement for the
game's Nakama online backend, so you and your friends can play together on **your own server** —
no official servers, no third-party matchmaking.

This branch is **backend-only**. For the rest of the project:

- **Game mod** (the thing that makes Marauders playable offline / PvE) → `linux-launcher` branch.
- **Reverse-engineering research** (Ghidra decomp, network map, the 78 `AwsN_*` RPC specs) →
  `reverse-engineering` branch.

## Read this first

**[`docs/BACKEND-REFERENCE.md`](docs/BACKEND-REFERENCE.md)** is the full working guide: the locked
architecture, exactly what nakama-lite replaces (the Nakama/AWS surface + the 78 `AwsN_*` RPCs),
where the AI runs (three placements, incl. the ORBIT / SAIN reference), dashboard + telemetry,
deployment, and the order of work.

## Layout

| path | what it is |
|---|---|
| `docs/BACKEND-REFERENCE.md` | the full backend plan — start here |
| `src/` | the nakama-lite server (Rust) — currently a skeleton |
| `Cargo.toml` | the nakama-lite crate |

## Status

**Planning complete; the Rust server has not been built yet.** Order of work:

1. **nakama-lite** (this crate) — the Rust backend. REST half first (no TLS needed on a LAN),
   then the websocket / RPC surface.
2. **Rust AI brain** — bot decisions computed off the game thread, delivered via `PvEBridge`.
3. **Launcher + dashboard** (Tauri) — join/play + the server / AI dashboard.

## Building

Once code lands, this is a normal Rust project:

```bash
cargo build              # debug
cargo build --release    # optimized
```

nakama-lite is a single static binary — runs on Windows and Linux, no Docker or database server
required.