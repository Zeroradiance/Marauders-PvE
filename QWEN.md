# QWEN.md — read AGENTS.md first

**`AGENTS.md` in this repo root is the single source of truth for AI agents.** Read it in full before
starting any task — it covers the reading order, the non-negotiable ground rules (game stays
read-only; no running/debugging without explicit consent; Rust-only tooling; evidence in-repo, never
`/tmp`), the current verified state, the Ghidra DB layout, the queued workstreams (each needs explicit
user go-ahead), and the parallel-work lanes.

Do not duplicate `AGENTS.md` content into other files; if you learn something durable, it goes into
`AGENTS.md` or `RE-STEP-TRACKER.md` (the project's dated memory).

A structured continuation skill lives at `.qwen/skills/marauders-re/SKILL.md` — use it when picking up
RE work (decompile retries, failure recovery, depositing evidence).