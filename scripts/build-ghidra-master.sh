#!/usr/bin/env bash
# ============================================================================
# build-ghidra-master.sh — reproducible recipe for building Ghidra from MASTER
# (a "12.3_DEV" build) to sit SIDE-BY-SIDE with the stable Ghidra 12.2 install.
#
# WHY THIS EXISTS
#   Ghidra master carries native-decompiler bug fixes that are NOT in any
#   released Ghidra. The headline one is #9700:
#       "Low-level Error: Forced merge caused intersection"
#   fixed in Ghidra/Features/Decompiler/src/decompile/cpp/merge.cc (+ .hh).
#   Stable 12.2 still has that bug. So any decompile failure whose reason is
#   "Forced merge caused intersection" must be retried with THIS build, not 12.2.
#   (12.3 is unreleased upstream; the latest official release is 12.2 — hence
#   "build from master" rather than "download 12.3".)
#
#   Verified 2026-12-20: this build recovered the two EOSSDK-Win64-Shipping.dll
#   forced-merge functions (FUN_1806f1230, FUN_1807198c0) that 12.2 could not.
#
# WHAT THIS SCRIPT DOES / DOES NOT DO
#   - It REPRODUCES the build. It does NOT commit the ~877 MB extracted tree or
#     the ~569 MB zip (that would bloat the local-git repo; GitHub caps files at
#     100 MB anyway). Re-run this script any time to regenerate the tool.
#   - Uses a throwaway project DB per build. Never point it at the 12.2 DB.
#
# PREREQUISITES (as installed on this machine)
#   - JDK 25+ ......... /usr/lib/jvm/java-27-openjdk  (build.gradle has NO
#                       toolchain/foojay auto-provisioning; it uses whatever JDK
#                       runs Gradle, so a 25+ JDK must be on JAVA_HOME)
#   - Gradle 9.1.0+ ... user-local ~/tools/gradle-9.9.3/bin/gradle (no root).
#                       The repo's own gradlew is missing gradle-wrapper.jar, so
#                       use this Gradle, not ./gradlew.
#   - gcc / g++ / make  for the native decompiler (Makefile-based, NOT cmake).
#   - ~10 GB free disk for clone + build. Full build ~6 min (834 tasks).
#
# OUTPUT
#   ghidra-master-src/build/dist/ghidra_12.3_DEV_<date>.zip
#   Extract it to a ghidra_12.3_DEV/ directory beside ghidra-12.2-dl/ to use it:
#     ./ghidra_12.3_DEV/support/analyzeHeadless ...   (same CLI as 12.2)
#
# USAGE
#   ./scripts/build-ghidra-master.sh              # clone (if needed) + build
#   ./scripts/build-ghidra-master.sh --no-clone   # build from existing source
#   Overrides:  BUILD_DIR=  GRADLE=  JAVA_HOME=  ./scripts/build-ghidra-master.sh
# ============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC_DIR="${BUILD_DIR:-$REPO_ROOT/ghidra-master-src}"
GRADLE="${GRADLE:-$HOME/tools/gradle-9.9.3/bin/gradle}"
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-27-openjdk}"
GHIDRA_REMOTE="https://github.com/NationalSecurityAgency/ghidra.git"

NO_CLONE=0
if [[ "${1:-}" == "--no-clone" ]]; then NO_CLONE=1; fi

# --- 1. Source tree ----------------------------------------------------------
if [[ ! -d "$SRC_DIR/.git" ]]; then
  if [[ $NO_CLONE -eq 1 ]]; then
    echo "!! $SRC_DIR/.git is missing but --no-clone was passed; nothing to build." >&2
    exit 1
  fi
  echo ">> Cloning Ghidra master (shallow) into $SRC_DIR ..."
  git clone --depth 1 "$GHIDRA_REMOTE" "$SRC_DIR"
else
  echo ">> Reusing existing source tree: $SRC_DIR"
fi

cd "$SRC_DIR"
echo ">> Commit:  $(git log -1 --format='%H  %ci')"
echo ">> Gradle:  $GRADLE"
echo ">> JAVA_HOME=$JAVA_HOME"

# --- 2. Build ----------------------------------------------------------------
# fetchDependencies.gradle pulls the third-party deps the build needs; run it
# first, then buildGhidra produces the distribution zip (incl. the native
# decompiler for this OS, compiled via the Decompiler Makefile).
"$GRADLE" -I gradle/support/fetchDependencies.gradle
"$GRADLE" buildGhidra

# --- 3. Report ---------------------------------------------------------------
echo ""
echo ">> Build finished. Distribution zip(s):"
ls -la build/dist/*.zip 2>/dev/null || { echo "!! no zip found in build/dist" >&2; exit 1; }
echo ""
echo ">> Next: extract the zip to a fresh ghidra_12.3_DEV/ directory beside"
echo ">>       ghidra-12.2-dl/ and use ghidra_12.3_DEV/support/analyzeHeadless."
echo ">>       Route 'Forced merge caused intersection' failures here (#9700 fix)."