# evidence/

Run logs and transcripts from live verification of the Rust backend and the
pve-bridge daemon. Each file records one verification session: the boot
environment, the commands run, and the observed output — the receipts behind
the claims in `docs/PORT-PLAN.md` §Status and `README.md`.

Evidence lives in the repo, never /tmp (standing rule). Game data stays out
of this repo; these files carry only our own tooling's output.