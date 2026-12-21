#!/usr/bin/env bash
# stage135 auto-relaunch — ae8d20 (monster 5) 24h re-run.
# User-approved 2026-12-19 (before stepping away): if stage131 (12h) exits
# WITHOUT banking ae8d20, fire stage135 (24h) automatically — no re-ask.
# This background task is the SOLE firer of stage135 (do not also fire manually).
set -u
PROJECT=/home/zeroradiance/Projects/marauders
DISASM=$PROJECT/exe-re-specs/disasm
PARAMS=$DISASM/.fix122-ae8d20-24h-params.json
SHARD=$DISASM/full-decomp/decomp-recovery-12.2-ae8d20-solo.jsonl
LOG=$DISASM/auto-relaunch-stage135.log
STAGE131_WRAPPER=3460248   # bash -c wrapper for the stage131 analyzeHeadless job

log() { echo "[auto-relaunch $(date '+%F %T')] $*" >> "$LOG"; }

log "armed; waiting for stage131 wrapper pid 3460248 to exit"

# If ae8d20 is already banked (stage131 finished before this armed), do nothing.
if grep -qE '"status" *: *"ok"' "$SHARD" 2>/dev/null; then
  log "shard already has an ok record — ae8d20 banked; NO relaunch"
  exit 0
fi

# Wait for stage131 to exit (guard against pid reuse by an unrelated process).
while true; do
  if ! kill -0 "$STAGE131_WRAPPER" 2>/dev/null; then
    break
  fi
  if ! tr '\0' ' ' < "/proc/3460248/cmdline" 2>/dev/null | grep -q 'marauders122'; then
    log "wrapper pid reused by unrelated process; proceeding to result check"
    break
  fi
  sleep 60
done

log "stage131 exited; verifying result"
sleep 5

# BANKED? Then no relaunch.
if grep -qE '"status" *: *"ok"' "$SHARD" 2>/dev/null; then
  log "ae8d20 BANKED (ok record present) — NO relaunch"
  exit 0
fi

# Not banked (timeout/crash/OOM) → fire stage135 (24h) in the foreground of this task.
log "ae8d20 NOT banked — firing stage135 (24h budget) NOW"
cd "$PROJECT" || exit 1
JAVA_HOME=/usr/lib/jvm/java-27-openjdk \
GHIDRA_HEADLESS_MAXMEM=12G \
CRAFT_FIX122_PARAMS="$PARAMS" \
./ghidra-12.2-dl/ghidra_12.2_PUBLIC/support/analyzeHeadless \
  "$PROJECT/ghidra-12.2-scratch" marauders122 \
  -process target-eae97d2fc03d -noanalysis \
  -scriptPath "$PROJECT/scripts/ghidra-query/share" -postscript Fix122.java \
  > "$DISASM/stage135-ae8d20-24h.log" 2>&1

log "stage135 exited — result in stage135-ae8d20-24h.log + shard decomp-recovery-12.2-ae8d20-24h.jsonl"