//@category CraftAnything.Query
// Full-decomp sweep: decompile EVERY function in the program and SAVE the
// pseudo-C text (DecompCoverage.java proves decompilability but keeps only
// statistics; this writes the actual C so "every function has output" is true).
// Ghidra 12.1.4 API. Parameters come from the file named by env
// CRAFT_DECOMP_ALL_PARAMS:
//   {"out_dir": "/abs/dir", "timeout_s": 60, "shard_size": 50000,
//    "max_functions": <optional int, first-N for testing>, "resume": true}
// Output: out_dir/decomp-all-NNN.jsonl shards (one JSON object per function:
// name, entry, size_bytes, status ok|empty|failed|timeout, reason on failure,
// c = pseudo-C on ok/empty) + decomp-all-summary.json.
// resume=true: skip functions already present in existing shards (safe re-run
// after an interruption; a torn final line is ignored).
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.decompiler.DecompiledFunction;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.listing.Program;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.BufferedWriter;
import java.io.FileWriter;
import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

public class DecompAll extends GhidraScript {

    @Override
    protected void run() throws Exception {
        String paramsPath = System.getenv("CRAFT_DECOMP_ALL_PARAMS");
        if (paramsPath == null) {
            printerr("CRAFT_DECOMP_ALL_PARAMS not set");
            return;
        }
        JsonObject params = JsonParser.parseString(
                Files.readString(Path.of(paramsPath))).getAsJsonObject();
        String outDir = params.get("out_dir").getAsString();
        int timeoutS = params.has("timeout_s") ? params.get("timeout_s").getAsInt() : 60;
        int shardSize = params.has("shard_size") ? params.get("shard_size").getAsInt() : 50000;
        int maxFunctions = params.has("max_functions") ? params.get("max_functions").getAsInt() : 0;
        boolean resume = !params.has("resume") || params.get("resume").getAsBoolean();

        Path out = Path.of(outDir);
        Files.createDirectories(out);

        Program program = currentProgram;
        Listing listing = program.getListing();

        List<Function> all = new ArrayList<>();
        java.util.Iterator<Function> it = listing.getFunctions(true);
        while (it.hasNext()) {
            all.add(it.next());
        }
        all.sort(Comparator.comparing(f -> f.getEntryPoint().getOffset()));
        int total = all.size();
        List<Function> work = (maxFunctions > 0 && maxFunctions < total)
                ? all.subList(0, maxFunctions) : all;

        // resume: collect names already present in existing shards
        Set<String> done = new HashSet<>();
        int nextShard = 0;
        if (resume) {
            java.io.File[] shards = out.toFile().listFiles(
                    (d, n) -> n.startsWith("decomp-all-") && n.endsWith(".jsonl"));
            if (shards != null) {
                for (java.io.File s : shards) {
                    // track highest shard index to continue numbering
                    String stem = s.getName();
                    String num = stem.substring("decomp-all-".length(), stem.length() - ".jsonl".length());
                    try { nextShard = Math.max(nextShard, Integer.parseInt(num) + 1); } catch (Exception ignore) {}
                    for (String line : Files.readAllLines(s.toPath())) {
                        if (line.trim().isEmpty()) continue;
                        try {
                            String nm = JsonParser.parseString(line).getAsJsonObject().get("name").getAsString();
                            done.add(nm);
                        } catch (Exception ignore) { /* torn final line — ignore */ }
                    }
                }
            }
        }

        println("DecompAll: program=" + program.getName()
                + " language=" + String.valueOf(program.getLanguage())
                + " total_functions=" + total
                + " work=" + work.size()
                + " resume_skipped=" + done.size()
                + " timeout_s=" + timeoutS
                + " shard_size=" + shardSize);

        DecompInterface decomp = new DecompInterface();
        decomp.setOptions(new DecompileOptions());
        decomp.openProgram(program);

        int shardIdx = nextShard;
        int inShard = 0;
        PrintWriter w = openShard(out, shardIdx);

        int ok = 0, empty = 0, failed = 0, timeout = 0, skipped = 0;
        com.google.gson.JsonArray failures = new com.google.gson.JsonArray();
        long startedMs = System.currentTimeMillis();
        int i = 0;

        for (Function fn : work) {
            i++;
            String name = fn.getName();
            if (done.contains(name)) { skipped++; continue; }

            String status;
            String reason = null;
            String code = null;
            try {
                DecompileResults dr = decomp.decompileFunction(fn, timeoutS, monitor);
                if (dr == null) {
                    status = "failed"; reason = "null_result";
                } else if (dr.isTimedOut()) {
                    status = "timeout"; reason = "timeout";
                } else if (dr.isCancelled()) {
                    status = "failed"; reason = "cancelled";
                } else if (dr.failedToStart()) {
                    status = "failed"; reason = "failed_to_start: " + dr.getErrorMessage();
                } else {
                    DecompiledFunction df = dr.getDecompiledFunction();
                    code = (df == null) ? null : df.getC();
                    if (code == null && dr.getErrorMessage() != null) {
                        status = "failed"; reason = "error: " + dr.getErrorMessage();
                    } else if (code == null || code.trim().isEmpty()) {
                        status = "empty"; code = "";
                    } else {
                        status = "ok";
                    }
                }
            } catch (Exception e) {
                status = "failed"; reason = "exception: " + e;
            }

            if ("ok".equals(status)) ok++;
            else if ("empty".equals(status)) empty++;
            else if ("timeout".equals(status)) timeout++;
            else failed++;
            if (!"ok".equals(status) && !"empty".equals(status)) {
                JsonObject f = new JsonObject();
                f.addProperty("name", name);
                f.addProperty("addr", fn.getEntryPoint().toString());
                f.addProperty("reason", reason);
                failures.add(f);
            }

            JsonObject rec = new JsonObject();
            rec.addProperty("name", name);
            rec.addProperty("entry", fn.getEntryPoint().toString());
            rec.addProperty("size_bytes", fn.getBody().getNumAddresses());
            rec.addProperty("status", status);
            if (reason != null) rec.addProperty("reason", reason);
            if ("ok".equals(status) || "empty".equals(status)) rec.addProperty("c", code);
            w.println(rec.toString());
            inShard++;

            if (inShard >= shardSize) {
                w.flush(); w.close();
                shardIdx++;
                w = openShard(out, shardIdx);
                inShard = 0;
            }
            if (i % 200 == 0) w.flush();
            if (i % 500 == 0 || i == work.size()) {
                println("progress: " + i + "/" + work.size()
                        + " ok=" + ok + " empty=" + empty
                        + " timeout=" + timeout + " failed=" + failed
                        + " skipped=" + skipped);
            }
        }

        w.flush(); w.close();
        decomp.closeProgram();

        long elapsedMs = System.currentTimeMillis() - startedMs;
        JsonObject summary = new JsonObject();
        summary.addProperty("program", program.getName());
        summary.addProperty("language", String.valueOf(program.getLanguage()));
        summary.addProperty("total_functions", total);
        summary.addProperty("work", work.size());
        summary.addProperty("resume_skipped", skipped);
        summary.addProperty("ok", ok);
        summary.addProperty("empty", empty);
        summary.addProperty("timeout", timeout);
        summary.addProperty("failed", failed);
        summary.addProperty("covered", ok + empty);
        summary.addProperty("elapsed_s", Math.round(elapsedMs / 100.0) / 10.0);
        summary.addProperty("failures_kept", failures.size());
        summary.add("failures", failures);
        Files.writeString(out.resolve("decomp-all-summary.json"), summary.toString());

        println("DecompAll: WROTE " + out.toString());
        println("DecompAll: total=" + total + " work=" + work.size()
                + " ok=" + ok + " empty=" + empty
                + " timeout=" + timeout + " failed=" + failed
                + " skipped=" + skipped
                + " elapsed_s=" + Math.round(elapsedMs / 100.0) / 10.0);
    }

    private PrintWriter openShard(Path out, int idx) throws Exception {
        Path p = out.resolve(String.format("decomp-all-%03d.jsonl", idx));
        return new PrintWriter(new BufferedWriter(new FileWriter(p.toFile(), true)));
    }
}