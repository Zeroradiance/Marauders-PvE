//@category CraftAnything.Query
// Failure-recovery PROBE: for functions that failed to decompile, test whether
// RE-LIFTING recovers them — remove the function, re-create it over the same
// body so its p-code is regenerated, re-decompile, then ABORT the transaction
// so the database is NEVER modified (the probe only learns whether a re-lift
// would produce C; applying a fix is a separate, deliberate step). This
// distinguishes a transient lift/hash bug (re-lift fixes it) from a
// deterministic one (re-lift re-confirms the failure).
// Ghidra 12.1.4 API. Params (env CRAFT_FIX_PARAMS):
//   {"targets":["0x..",...], "out":"/abs.json", "timeout_min":30}
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.decompiler.DecompiledFunction;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionManager;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.listing.Program;
import ghidra.program.model.symbol.SourceType;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.file.Files;
import java.nio.file.Path;

public class FixDecompFails extends GhidraScript {

    @Override
    protected void run() throws Exception {
        String pp = System.getenv("CRAFT_FIX_PARAMS");
        if (pp == null) { printerr("CRAFT_FIX_PARAMS not set"); return; }
        JsonObject p = JsonParser.parseString(Files.readString(Path.of(pp))).getAsJsonObject();
        JsonArray targets = p.getAsJsonArray("targets");
        String outPath = p.get("out").getAsString();
        int timeoutMin = p.has("timeout_min") ? p.get("timeout_min").getAsInt() : 30;

        Program program = currentProgram;
        Listing listing = program.getListing();
        FunctionManager fm = program.getFunctionManager();

        DecompInterface decomp = new DecompInterface();
        decomp.setOptions(new DecompileOptions());
        decomp.openProgram(program);

        JsonArray results = new JsonArray();
        for (JsonElement te : targets) {
            String q = te.getAsString().trim();
            JsonObject rec = new JsonObject();
            rec.addProperty("query", q);
            String name = "?";
            try {
                Address addr = program.getAddressFactory().getAddress(q);
                Function fn = listing.getFunctionAt(addr);
                if (fn == null) fn = listing.getFunctionContaining(addr);
                if (fn == null) { rec.addProperty("error", "no_function"); results.add(rec); continue; }
                name = fn.getName();
                Address entry = fn.getEntryPoint();
                AddressSet body = new AddressSet(fn.getBody());
                rec.addProperty("name", name);
                rec.addProperty("entry", entry.toString());
                rec.addProperty("size_bytes", body.getNumAddresses());

                // baseline: confirm it still fails on the untouched function
                String baseErr = decompileOne(decomp, fn, timeoutMin, rec, "baseline");

                // re-lift probe: remove + re-create over the same body, decompile,
                // then ALWAYS abort so the DB is unchanged.
                String reliftErr = null;
                int txId = -1;
                try {
                    txId = program.startTransaction("relift-probe-" + name);
                    fm.removeFunction(entry);
                    Function nf = fm.createFunction(name, entry, body, SourceType.DEFAULT);
                    reliftErr = decompileOne(decomp, nf, timeoutMin, rec, "relift");
                } catch (Exception e) {
                    reliftErr = "relift_exception: " + e;
                    rec.addProperty("relift_exception", String.valueOf(e));
                } finally {
                    if (txId >= 0) {
                        try { program.endTransaction(txId, false); } catch (Exception ignore) {}
                    }
                }

                rec.addProperty("baseline_error", baseErr == null ? "(ok)" : baseErr);
                rec.addProperty("relift_error", reliftErr == null ? "(ok)" : reliftErr);
                boolean reliftWorks = rec.has("relift_c");
                rec.addProperty("relift_recovers", reliftWorks);
            } catch (Exception e) {
                rec.addProperty("exception", String.valueOf(e));
            }
            results.add(rec);
            println("FIXPROBE " + q + " " + name + " -> baseline="
                    + (rec.has("baseline_c") ? "ok" : "fail") + " relift="
                    + (rec.has("relift_c") ? "RECOVERS" : "no"));
        }
        decomp.closeProgram();

        JsonObject root = new JsonObject();
        root.addProperty("program", program.getName());
        root.add("results", results);
        Files.writeString(Path.of(outPath), root.toString());
        println("FixDecompFails: WROTE " + outPath);
    }

    // Decompile fn; on success store "<tag>_c" + "<tag>_c_len" on rec; return
    // the error string, or null on success.
    private String decompileOne(DecompInterface decomp, Function fn, int timeoutMin,
            JsonObject rec, String tag) {
        if (fn == null) return "no_function";
        try {
            DecompileResults dr = decomp.decompileFunction(fn, timeoutMin, monitor);
            if (dr != null && dr.decompileCompleted()) {
                DecompiledFunction df = dr.getDecompiledFunction();
                String c = (df == null) ? null : df.getC();
                if (c != null) {
                    rec.addProperty(tag + "_c_len", c.length());
                    rec.addProperty(tag + "_c", c);
                    return null;
                }
                return "null_c";
            }
            return dr == null ? "null_result" : dr.getErrorMessage();
        } catch (Exception e) {
            return "exception: " + e;
        }
    }
}