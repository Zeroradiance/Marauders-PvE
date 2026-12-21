//@category CraftAnything.Query
// Decompiler coverage sweep for a fully-analysed program: confirms the
// decompiler can actually produce C for the binary's function population.
// Ghidra 12.1.4 API. Parameters come from the file named by env
// CRAFT_DECOMP_PARAMS:
//   {"out": "/abs/path.json", "sample_target": 500, "timeout_s": 10,
//    "full": false}
//   full=true  -> every function (impractical on a 236k-function binary)
//   full=false -> deterministic seeded shuffle over the address-sorted
//                  function list, first `sample_target` taken
// Classification per function:
//   ok     - decompiled to non-empty C
//   empty  - decompiled successfully but body empty (thunks/stubs)
//   failed - null result, job error, or timeout
// Writes JSON to "out" and prints "DecompCoverage: WROTE <path>".

import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.decompiler.DecompiledFunction;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.listing.Program;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Random;

public class DecompCoverage extends GhidraScript {

    private static final long SAMPLE_SEED = 0x4D415244L; // "MARD"
    private static final int MAX_FAILURES_KEPT = 200;

    @Override
    protected void run() throws Exception {
        String paramsPath = System.getenv("CRAFT_DECOMP_PARAMS");
        if (paramsPath == null) {
            printerr("CRAFT_DECOMP_PARAMS not set");
            return;
        }
        String paramsJson = Files.readString(Path.of(paramsPath));
        JsonObject params = JsonParser.parseString(paramsJson).getAsJsonObject();
        String outPath = params.get("out").getAsString();
        int sampleTarget = params.has("sample_target")
                ? params.get("sample_target").getAsInt() : 500;
        int timeoutS = params.has("timeout_s")
                ? params.get("timeout_s").getAsInt() : 10;
        boolean full = params.has("full") && params.get("full").getAsBoolean();

        Program program = currentProgram;
        Listing listing = program.getListing();

        List<Function> all = new ArrayList<>();
        java.util.Iterator<Function> it = listing.getFunctions(true);
        while (it.hasNext()) {
            all.add(it.next());
        }
        all.sort(Comparator.comparing(f -> f.getEntryPoint().getOffset()));

        List<Function> sample;
        if (full) {
            sample = all;
        } else {
            // deterministic shuffle so the sample is spread across the whole
            // address space and not aliased to any regular layout
            List<Function> shuffled = new ArrayList<>(all);
            java.util.Collections.shuffle(shuffled, new Random(SAMPLE_SEED));
            sample = shuffled.subList(0, Math.min(sampleTarget, shuffled.size()));
        }

        println("DecompCoverage: program=" + program.getName()
                + " language=" + String.valueOf(program.getLanguage())
                + " total_functions=" + all.size()
                + " sampled=" + sample.size()
                + " full=" + full
                + " timeout_s=" + timeoutS);

        DecompInterface decomp = new DecompInterface();
        decomp.setOptions(new DecompileOptions());
        decomp.openProgram(program);

        int ok = 0;
        int empty = 0;
        int failed = 0;
        JsonArray failures = new JsonArray();
        long totalMs = 0;
        long startedMs = System.currentTimeMillis();

        int i = 0;
        for (Function fn : sample) {
            i++;
            String reason = null;
            String code = null;
            try {
                long t0 = System.nanoTime();
                DecompileResults dr = decomp.decompileFunction(fn, timeoutS, monitor);
                totalMs += (System.nanoTime() - t0) / 1_000_000;
                if (dr == null) {
                    reason = "null_result";
                } else if (dr.isTimedOut()) {
                    reason = "timeout";
                } else if (dr.isCancelled()) {
                    reason = "cancelled";
                } else if (dr.failedToStart()) {
                    reason = "failed_to_start: " + dr.getErrorMessage();
                } else {
                    DecompiledFunction df = dr.getDecompiledFunction();
                    code = (df == null) ? null : df.getC();
                    if (code == null && dr.getErrorMessage() != null) {
                        reason = "error: " + dr.getErrorMessage();
                    }
                }
            } catch (Exception e) {
                reason = "exception: " + e;
            }

            if (reason != null) {
                failed++;
                if (failures.size() < MAX_FAILURES_KEPT) {
                    JsonObject f = new JsonObject();
                    f.addProperty("addr", fn.getEntryPoint().toString());
                    f.addProperty("name", fn.getName());
                    f.addProperty("reason", reason);
                    failures.add(f);
                }
            } else if (code == null || code.trim().isEmpty()) {
                empty++;
            } else {
                ok++;
            }

            if (i % 25 == 0 || i == sample.size()) {
                println("progress: " + i + "/" + sample.size()
                        + " ok=" + ok + " empty=" + empty + " failed=" + failed);
            }
        }

        decomp.closeProgram();
        long elapsedMs = System.currentTimeMillis() - startedMs;
        double coveragePct = sample.isEmpty() ? 0.0
                : 100.0 * (ok + empty) / sample.size();

        JsonObject root = new JsonObject();
        root.addProperty("program", program.getName());
        root.addProperty("language", String.valueOf(program.getLanguage()));
        root.addProperty("total_functions", all.size());
        root.addProperty("sampled", sample.size());
        root.addProperty("full", full);
        root.addProperty("sample_seed", SAMPLE_SEED);
        root.addProperty("timeout_s", timeoutS);
        root.addProperty("decompile_ok", ok);
        root.addProperty("decompile_empty", empty);
        root.addProperty("decompile_failed", failed);
        root.addProperty("coverage_pct", Math.round(coveragePct * 100.0) / 100.0);
        root.addProperty("elapsed_s", Math.round(elapsedMs / 100.0) / 10.0);
        root.addProperty("avg_decompile_ms",
                sample.isEmpty() ? 0 : Math.round((double) totalMs / sample.size()));
        root.addProperty("failures_kept", failures.size());
        root.add("failures", failures);

        Files.writeString(Path.of(outPath), root.toString());
        println("DecompCoverage: WROTE " + outPath);
        println("DecompCoverage: total=" + all.size() + " sampled=" + sample.size()
                + " ok=" + ok + " empty=" + empty + " failed=" + failed
                + " coverage_pct=" + Math.round(coveragePct * 100.0) / 100.0);
    }
}