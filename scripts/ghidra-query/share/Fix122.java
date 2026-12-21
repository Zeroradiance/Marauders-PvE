//@category CraftAnything.Fix122
// Ghidra re-decompile probe. Decompiles a fixed list of functions that failed
// under one Ghidra build, to test whether a newer build's decompiler recovers
// them (12.2 fixed varnode-hash + illegal-op-iblock; 12.3_DEV fixes #9700
// forced-merge). Version-agnostic: stamps the running Ghidra version into the
// output so multi-version recovery shards consolidate unambiguously.
// Read-only in effect: no transactions, no re-lift, DB untouched.
// Params come from the file named by env CRAFT_FIX122_PARAMS:
//   {"queries": ["0x140563900", ...], "out": "/abs/path.json", "timeout_min": 30}
import ghidra.app.script.GhidraScript;
import ghidra.framework.Application;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.listing.Program;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.nio.file.Files;
import java.nio.file.Path;
import java.io.BufferedWriter;
import java.io.FileWriter;

public class Fix122 extends GhidraScript {

    @Override
    protected void run() throws Exception {
        String paramsPath = System.getenv("CRAFT_FIX122_PARAMS");
        if (paramsPath == null) {
            printerr("CRAFT_FIX122_PARAMS not set");
            return;
        }
        JsonObject params = JsonParser
                .parseString(Files.readString(Path.of(paramsPath))).getAsJsonObject();
        JsonArray queries = params.getAsJsonArray("queries");
        String outPath = params.get("out").getAsString();
        int timeoutMin = params.has("timeout_min")
                ? params.get("timeout_min").getAsInt() : 30;
        // Ghidra's decompiler enforces an INTERNAL process timeout (default
        // ~30s) via DecompileOptions.decompileTimeoutSeconds, independent of
        // the outer timeoutMin passed to decompileFunction(). The 12.1.4
        // "Response buffer size exceeded" wall is DecompileOptions payload
        // limit (MB). Raise both so a huge function gets a real chance.
        int procTimeoutSecs = params.has("process_timeout_secs")
                ? params.get("process_timeout_secs").getAsInt() : 1800;
        int payloadMb = params.has("payload_mb")
                ? params.get("payload_mb").getAsInt() : 1024;
        // The 2nd arg to decompileFunction() is a per-call timeout. Empirically
        // it is the BINDING cap for the ~60s monster failures: they were passed
        // 60 here and were cut at ~60s ("process: timeout") even with
        // setDefaultTimeout(3600) — the effective per-function budget is the
        // SMALLER of this arg and the internal watchdog, so raising only the
        // watchdog left them failing at ~60s. (DecompAll names this arg
        // timeoutS = seconds.) Give it real headroom for huge functions.
        int fnTimeoutSecs = params.has("fn_timeout_secs")
                ? params.get("fn_timeout_secs").getAsInt() : timeoutMin;
        // Optional: also emit a recovery JSONL shard in the EXACT DecompAll
        // record format ({name,entry,size_bytes,status,c}) so the recovered C
        // drops straight into the full-decomp store alongside the sweep output.
        String recoveryOut = params.has("recovery_out")
                ? params.get("recovery_out").getAsString() : null;

        Program program = currentProgram;
        Listing listing = program.getListing();
        println("Fix122: program=" + program.getName()
                + " language=" + String.valueOf(program.getLanguage())
                + " queries=" + queries.size() + " timeout_min=" + timeoutMin
                + " fn_timeout_secs=" + fnTimeoutSecs
                + " process_timeout_secs=" + procTimeoutSecs
                + " payload_mb=" + payloadMb);

        DecompInterface decomp = new DecompInterface();
        DecompileOptions opts = new DecompileOptions();
        // Only override the internal process timeout if asked.
        if (params.has("process_timeout_secs")) {
            opts.setDefaultTimeout(procTimeoutSecs);
        }
        // Only override the payload limit if asked, and clamp it: the
        // decompiler converts MB->bytes in 32-bit arithmetic, so >=2048 MB
        // overflows int and makes EVERY decompile fail instantly with an
        // empty error. Cap at 2000 MB.
        if (params.has("payload_mb") && payloadMb > 0) {
            int clamped = Math.min(payloadMb, 2000);
            if (clamped != payloadMb) {
                println("Fix122: payload_mb " + payloadMb + " clamped to " + clamped);
            }
            opts.setMaxPayloadMBytes(clamped);
        }
        decomp.setOptions(opts);
        decomp.openProgram(program);

        JsonArray results = new JsonArray();
        int ok = 0, fail = 0;
        BufferedWriter recoveryWriter = null;
        if (recoveryOut != null) {
            recoveryWriter = new BufferedWriter(new FileWriter(recoveryOut));
            println("Fix122: recovery shard -> " + recoveryOut);
        }
        for (JsonElement qe : queries) {
            String q = qe.getAsString().trim();
            JsonObject out = new JsonObject();
            out.addProperty("query", q);
            Address addr = program.getAddressFactory().getAddress(q);
            if (addr == null) {
                out.addProperty("status", "BAD_ADDRESS");
                results.add(out); fail++; continue;
            }
            Function fn = listing.getFunctionAt(addr);
            if (fn == null) fn = listing.getFunctionContaining(addr);
            if (fn == null) {
                out.addProperty("status", "NO_FUNCTION");
                results.add(out); fail++; continue;
            }
            out.addProperty("name", fn.getName());
            out.addProperty("entry", fn.getEntryPoint().toString());
            out.addProperty("size_bytes", fn.getBody().getNumAddresses());
            long t0 = System.currentTimeMillis();
            try {
                DecompileResults dr = decomp.decompileFunction(fn, fnTimeoutSecs, monitor);
                out.addProperty("elapsed_ms", System.currentTimeMillis() - t0);
                if (dr != null && dr.decompileCompleted()) {
                    String c = dr.getDecompiledFunction().getC();
                    out.addProperty("status", "OK");
                    out.addProperty("decompile_len", c.length());
                    out.addProperty("decompile", c);
                    ok++;
                    if (recoveryWriter != null) {
                        // DecompAll record format so it merges into the store.
                        JsonObject rec = new JsonObject();
                        rec.addProperty("name", fn.getName());
                        rec.addProperty("entry", fn.getEntryPoint().toString());
                        rec.addProperty("size_bytes",
                                fn.getBody().getNumAddresses());
                        rec.addProperty("status", "ok");
                        rec.addProperty("c", c);
                        recoveryWriter.write(rec.toString());
                        recoveryWriter.newLine();
                        // Flush + force to disk immediately so a banked monster
                        // survives even if this job is killed mid-run. (Without
                        // this, BufferedWriter holds the record in an 8KB buffer
                        // and a kill loses it — that is exactly how FUN_141b90620
                        // was lost despite logging "-> OK" in stage127.)
                        recoveryWriter.flush();
                    }
                    println("  -> OK  " + q + " (" + fn.getName() + ", "
                            + c.length() + " chars, "
                            + out.get("elapsed_ms").getAsLong() + " ms)");
                } else {
                    out.addProperty("status", "FAIL");
                    out.addProperty("decompile_error",
                            dr == null ? "null results" : dr.getErrorMessage());
                    fail++;
                    println("  -> FAIL " + q + " (" + fn.getName() + "): "
                            + (dr == null ? "null" : dr.getErrorMessage()));
                }
            } catch (Exception e) {
                out.addProperty("status", "EXCEPTION");
                out.addProperty("decompile_error", String.valueOf(e));
                fail++;
                println("  -> EXC  " + q + ": " + e);
            }
            results.add(out);
        }
        decomp.closeProgram();
        if (recoveryWriter != null) {
            recoveryWriter.close();
            println("Fix122: recovery shard closed (" + ok + " records)");
        }

        // Self-describe which Ghidra build produced this record so multi-version
        // recovery shards consolidate unambiguously. Override via "ghidra_label"
        // param if runtime detection is unavailable.
        String ghidraLabel;
        if (params.has("ghidra_label")) {
            ghidraLabel = params.get("ghidra_label").getAsString();
        } else {
            try {
                ghidraLabel = Application.getApplicationVersion();
            } catch (Throwable t) {
                ghidraLabel = "unknown";
            }
        }
        JsonObject root = new JsonObject();
        root.addProperty("program", program.getName());
        root.addProperty("ghidra", ghidraLabel);
        root.addProperty("ok", ok);
        root.addProperty("fail", fail);
        root.addProperty("recovery_out", recoveryOut == null ? "" : recoveryOut);
        root.add("results", results);
        Files.writeString(Path.of(outPath), root.toString());
        println("Fix122: WROTE " + outPath + "  ok=" + ok + " fail=" + fail);
    }
}