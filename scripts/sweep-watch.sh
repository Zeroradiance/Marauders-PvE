#!/bin/bash
# sweep-watch — gate for the periodic Marauders decomp-sweep update cron.
# Prints a concise "SWEEP WATCH" status line ONLY when something meaningful
# changed (a DLL completed, a sweep finished, a new failure appeared) or every
# 3rd tick (heartbeat, so a long quiet DLL analysis still checks in). Empty
# stdout + exit 0 = the cron fire is skipped (no spam). Read-only throughout.
set -u
DISASM=/home/zeroradiance/Projects/marauders/exe-re-specs/disasm
CURSOR="$DISASM/.sweep-watch-cursor"
EXE_SUM="$DISASM/full-decomp/decomp-all-summary.json"
DLL_SUM="$DISASM/dll-decomp/dll-sweep-summary.json"
EXE_LOG="$DISASM/full-decomp-sweep.log"

# exe state from the last progress line (cheap — no grep over the big JSONL)
LAST_PROG=$(grep -E 'progress:' "$EXE_LOG" 2>/dev/null | tail -1)
EXE_PROG=$(echo "$LAST_PROG" | grep -oE '[0-9]+/232886' | head -1)
EXE_FAILS=$(echo "$LAST_PROG" | grep -oE 'failed=[0-9]+' | grep -oE '[0-9]+' | head -1)
EXE_TMO=$(echo "$LAST_PROG" | grep -oE 'timeout=[0-9]+' | grep -oE '[0-9]+' | head -1)
EXE_DONE=no; [ -f "$EXE_SUM" ] && EXE_DONE=yes
[ -z "$EXE_FAILS" ] && EXE_FAILS=0
[ -z "$EXE_TMO" ] && EXE_TMO=0
FAILS=$((EXE_FAILS + EXE_TMO))

# DLL state
DLL_COUNT=$(find "$DISASM/dll-decomp" -name 'decomp-all-summary.json' 2>/dev/null | wc -l | tr -d ' ')
DLL_DONE=no; [ -f "$DLL_SUM" ] && DLL_DONE=yes

# coarse state used for change detection (NOT raw exe progress — too jumpy)
COARSE="exedone=$EXE_DONE dllcount=$DLL_COUNT dlldone=$DLL_DONE fails=$FAILS"

TICK=0; LAST=""
if [ -f "$CURSOR" ]; then
  TICK=$(sed -n '1p' "$CURSOR" 2>/dev/null | tr -d ' \n')
  LAST=$(sed -n '2p' "$CURSOR" 2>/dev/null)
  case "$TICK" in ''|*[!0-9]*) TICK=0 ;; esac
fi
TICK=$((TICK + 1))
echo "tick=$TICK" > "$CURSOR"
echo "$COARSE" >> "$CURSOR"

CHANGED=no; [ "$COARSE" != "$LAST" ] && CHANGED=yes
HEARTBEAT=no; [ $((TICK % 3)) -eq 0 ] && HEARTBEAT=yes

if [ "$CHANGED" = yes ] || [ "$HEARTBEAT" = yes ]; then
  WHY="progress"
  [ "$CHANGED" = no ] && WHY="heartbeat"
  echo "SWEEP WATCH ($(date -u '+%H:%M UTC'), $WHY) | exe: ${EXE_PROG:-?} done=$EXE_DONE failures=$FAILS | DLL: $DLL_COUNT/50 swept done=$DLL_DONE"
fi
exit 0