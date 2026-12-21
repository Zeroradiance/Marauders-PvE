#!/usr/bin/env bash
# Parallel DLL recovery driver — lane 2 (ghidra-12.2-dlls-scratch2)
# Runs stages 138-141 sequentially on the second lane while embree (stage137)
# finishes on lane 1. Launched 2026-12-20 after user approved parallelization.
set -u
cd /home/zeroradiance/Projects/marauders
export JAVA_HOME=/usr/lib/jvm/java-27-openjdk
export GHIDRA_HEADLESS_MAXMEM=12G
for entry in "d3dcompiler47|d3dcompiler_47.dll|stage138" "d3dcompiler43|d3dcompiler_43.dll|stage139" "apexdestr|APEX_Destructible_x64.dll|stage140" "dbghelp|dbghelp.dll|stage141"; do
  IFS='|' read -r tag dll stage <<< "$entry"
  echo "=== START $stage $dll $(date -Is) ==="
  CRAFT_FIX122_PARAMS="$PWD/exe-re-specs/disasm/.fix122-dll-${tag}-params.json" ./ghidra-12.2-dl/ghidra_12.2_PUBLIC/support/analyzeHeadless "$PWD/ghidra-12.2-dlls-scratch2" dlls-project -process "$dll" -noanalysis -scriptPath "$PWD/scripts/ghidra-query/share" -postscript Fix122.java > "$PWD/exe-re-specs/disasm/${stage}-dll-${tag}-12.2.log" 2>&1
  echo "=== END $stage $dll exit=$? $(date -Is) ==="
done
echo "=== PARALLEL DRIVER COMPLETE $(date -Is) ==="
