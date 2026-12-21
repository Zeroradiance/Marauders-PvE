//@category CraftAnything.Query
// Queries a fully-analysed Ghidra program (no re-analysis) for decompilation,
// disassembly, callers/callees, referenced strings and xrefs.
// Ghidra 12.1.4 API: listing.Data (not model.data.Data), Function has no
// getLength/getBody().getLength(), callers/callees via getCalling/edFunctions,
// operand refs via ReferenceManager.getReferencesFrom(instruction address).
// Parameters come from the file named by env CRAFT_QUERY_PARAMS:
//   {"queries": ["0x1408ee0e0", "FUN_...", ...], "out": "/abs/path.json",
//    "max_disasm_lines": 20000, "decompile_timeout_s": 120}
// Results JSON is written to "out".

import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Data;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.listing.Program;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.ReferenceManager;
import ghidra.program.model.symbol.Symbol;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashSet;
import java.util.Set;

public class CraftQuery extends GhidraScript {

    @Override
    protected void run() throws Exception {
        String paramsPath = System.getenv("CRAFT_QUERY_PARAMS");
        if (paramsPath == null) {
            printerr("CRAFT_QUERY_PARAMS not set");
            return;
        }
        String paramsJson = Files.readString(Path.of(paramsPath));
        JsonObject params = JsonParser.parseString(paramsJson).getAsJsonObject();
        JsonArray queries = params.getAsJsonArray("queries");
        String outPath = params.get("out").getAsString();
        int maxDisasm = params.has("max_disasm_lines")
                ? params.get("max_disasm_lines").getAsInt() : 20000;
        int timeoutS = params.has("decompile_timeout_s")
                ? params.get("decompile_timeout_s").getAsInt() : 120;
        // Ghidra's decompileFunction() timeout is in MINUTES. Passing the
        // tool's seconds value verbatim yields a multi-hour "timeout"
        // (runaway guard disabled); a pathological function can then grow
        // unbounded and OOM the host. Convert, and cap as a hard backstop.
        int timeoutMin;
        if (params.has("decompile_timeout_min")) {
            // explicit override — honored as-is (deliberate long retries of
            // known-huge functions); the runaway backstop below does not apply
            timeoutMin = params.get("decompile_timeout_min").getAsInt();
        } else {
            // derived default — capped as a hard runaway backstop
            timeoutMin = Math.min(Math.max(1, (timeoutS + 59) / 60), 3);
        }

        Program program = currentProgram;
        Listing listing = program.getListing();
        ReferenceManager refMgr = program.getReferenceManager();

        DecompInterface decomp = new DecompInterface();
        decomp.setOptions(new DecompileOptions());
        decomp.openProgram(program);

        println("CraftQuery: program=" + program.getName()
                + " language=" + String.valueOf(program.getLanguage())
                + " queries=" + queries.size());

        JsonArray results = new JsonArray();
        for (JsonElement qe : queries) {
            String q = qe.getAsString().trim();
            JsonObject out = new JsonObject();
            out.addProperty("query", q);
            try {
                resolveOne(program, listing, refMgr, decomp, q, out, maxDisasm, timeoutMin);
            } catch (Exception e) {
                out.addProperty("error", "exception: " + e);
            }
            results.add(out);
            println("done: " + q + " -> " + (out.has("error") ? out.get("error").getAsString()
                    : out.has("entry") ? out.get("entry").getAsString() : "data@" + q));
        }
        decomp.closeProgram();

        JsonObject root = new JsonObject();
        root.addProperty("program", program.getName());
        root.add("results", results);
        Files.writeString(Path.of(outPath), root.toString());
        println("CraftQuery: WROTE " + outPath);
    }

    private void resolveOne(Program program, Listing listing, ReferenceManager refMgr,
            DecompInterface decomp, String q, JsonObject out, int maxDisasm, int timeoutMin)
            throws Exception {
        // pointer-table dump mode: ptr:0xADDR[:COUNT]
        if (q.startsWith("ptr:")) {
            String rest = q.substring(4);
            String[] parts = rest.split(":");
            Address base = program.getAddressFactory().getAddress(parts[0]);
            if (base == null) {
                out.addProperty("error", "bad_address");
                return;
            }
            int count = parts.length > 1 ? Integer.parseInt(parts[1]) : 16;
            out.addProperty("kind", "ptrdump");
            out.addProperty("base", base.toString());
            JsonArray entries = new JsonArray();
            for (int i = 0; i < count; i++) {
                Address slot;
                try {
                    slot = base.add((long) i * 8);
                } catch (Exception oe) {
                    break;
                }
                byte[] bytes = new byte[8];
                int nread;
                try {
                    nread = program.getMemory().getBytes(slot, bytes);
                } catch (Exception me) {
                    break;
                }
                if (nread < 8) break;
                long val = 0;
                for (int b = 7; b >= 0; b--) val = (val << 8) | (bytes[b] & 0xff);
                JsonObject e = new JsonObject();
                e.addProperty("slot", slot.toString());
                e.addProperty("value", "0x" + Long.toHexString(val));
                String res = "unknown";
                if (val != 0) {
                    try {
                        Address tgt = program.getAddressFactory()
                                .getDefaultAddressSpace().getAddress(val);
                        if (tgt != null) {
                            Function f = listing.getFunctionAt(tgt);
                            if (f != null) {
                                res = "function:" + f.getName();
                            } else {
                                Data dd = listing.getDataAt(tgt);
                                if (dd != null && dd.hasStringValue()
                                        && dd.getValue() != null) {
                                    res = "string:" + dd.getValue().toString();
                                } else {
                                    res = "data";
                                }
                            }
                        }
                    } catch (Exception re) {
                        res = "unresolvable";
                    }
                }
                e.addProperty("resolution", res);
                entries.add(e);
            }
            out.add("entries", entries);
            return;
        }

        Address addr = null;
        if (q.startsWith("0x") || q.startsWith("0X")) {
            addr = program.getAddressFactory().getAddress(q);
            if (addr == null) {
                out.addProperty("error", "bad_address");
                return;
            }
        } else {
            // symbol name lookup
            Symbol sym = null;
            var it = program.getSymbolTable().getSymbols(q);
            while (it.hasNext()) {
                Symbol s = it.next();
                if (s.getAddress() != null && s.isPrimary()) { sym = s; break; }
            }
            if (sym == null) {
                out.addProperty("error", "symbol_not_found");
                return;
            }
            addr = sym.getAddress();
            out.addProperty("symbol", q);
        }
        out.addProperty("address", addr.toString());

        Function fn = listing.getFunctionAt(addr);
        if (fn == null) {
            fn = listing.getFunctionContaining(addr);
        }
        if (fn == null) {
            // not code: report data at the address + xrefs (string-table lookups etc.)
            out.addProperty("kind", "data");
            Data d = listing.getDataAt(addr);
            if (d != null) {
                out.addProperty("data_type", d.getDataType().getName());
                if (d.hasStringValue() && d.getValue() != null) {
                    out.addProperty("string_value", d.getValue().toString());
                }
                String dv = d.getValue() == null ? null : d.getValue().toString();
                out.addProperty("data_value", dv);
            } else {
                out.addProperty("kind", "no_data");
            }
            JsonArray xrefs = new JsonArray();
            for (Reference ref : refMgr.getReferencesTo(addr)) {
                JsonObject x = new JsonObject();
                x.addProperty("from", ref.getFromAddress().toString());
                x.addProperty("type", ref.getReferenceType().getName());
                Function fromFn = listing.getFunctionContaining(ref.getFromAddress());
                x.addProperty("from_function",
                        fromFn == null ? "?" : fromFn.getName());
                xrefs.add(x);
            }
            out.add("xrefs_to", xrefs);
            out.addProperty("xref_count", xrefs.size());
            return;
        }

        out.addProperty("kind", "function");
        out.addProperty("entry", fn.getEntryPoint().toString());
        out.addProperty("name", fn.getName());
        out.addProperty("namespace", fn.getParentNamespace().getName(true));
        out.addProperty("size_bytes", fn.getBody().getNumAddresses());
        out.addProperty("signature", fn.getPrototypeString(true, false));

        // decompile (Ghidra's real decompiler)
        try {
            DecompileResults dr = decomp.decompileFunction(fn, timeoutMin, monitor);
            if (dr != null && dr.decompileCompleted()) {
                String c = dr.getDecompiledFunction().getC();
                out.addProperty("decompile", c);
                out.addProperty("decompile_len", c.length());
            } else {
                out.addProperty("decompile_error",
                        dr == null ? "null results" : dr.getErrorMessage());
            }
        } catch (Exception e) {
            out.addProperty("decompile_error", "exception: " + e);
        }

        // disassembly listing
        JsonArray disasm = new JsonArray();
        int count = 0;
        for (Instruction instr : listing.getInstructions(fn.getBody(), true)) {
            if (count++ >= maxDisasm) break;
            JsonObject ix = new JsonObject();
            ix.addProperty("addr", instr.getAddress().toString());
            ix.addProperty("text", instr.toString());
            disasm.add(ix);
        }
        out.add("disasm", disasm);
        out.addProperty("disasm_truncated", count >= maxDisasm);

        // callers via the function API
        JsonArray callers = new JsonArray();
        try {
            Set<Function> callSet = fn.getCallingFunctions(monitor);
            for (Function caller : callSet) {
                if (caller == null) continue;
                JsonObject c = new JsonObject();
                c.addProperty("name", caller.getName());
                c.addProperty("entry", caller.getEntryPoint().toString());
                callers.add(c);
            }
        } catch (Exception e) {
            out.addProperty("callers_error", String.valueOf(e));
        }
        out.add("callers", callers);

        // callees via the function API
        JsonArray callees = new JsonArray();
        try {
            Set<Function> calledSet = fn.getCalledFunctions(monitor);
            for (Function callee : calledSet) {
                if (callee == null) continue;
                JsonObject cc = new JsonObject();
                cc.addProperty("name", callee.getName());
                cc.addProperty("entry", callee.getEntryPoint().toString());
                callees.add(cc);
            }
        } catch (Exception e) {
            out.addProperty("callees_error", String.valueOf(e));
        }
        out.add("callees", callees);

        // strings referenced from the function body: operand refs per instruction
        JsonArray strings = new JsonArray();
        LinkedHashSet<String> seenStrings = new LinkedHashSet<>();
        for (Instruction instr : listing.getInstructions(fn.getBody(), true)) {
            for (Reference ref : refMgr.getReferencesFrom(instr.getAddress())) {
                Data d = listing.getDataAt(ref.getToAddress());
                if (d == null || !d.hasStringValue()) continue;
                String val = d.getValue() == null ? null : d.getValue().toString();
                String key = ref.getToAddress() + ":" + val;
                if (val == null || !seenStrings.add(key)) continue;
                JsonObject s = new JsonObject();
                s.addProperty("addr", ref.getToAddress().toString());
                s.addProperty("value", val);
                strings.add(s);
            }
        }
        out.add("strings", strings);

        // all xrefs to the entry point
        JsonArray xrefs = new JsonArray();
        for (Reference ref : refMgr.getReferencesTo(fn.getEntryPoint())) {
            JsonObject x = new JsonObject();
            x.addProperty("from", ref.getFromAddress().toString());
            x.addProperty("type", ref.getReferenceType().getName());
            Function fromFn = listing.getFunctionContaining(ref.getFromAddress());
            x.addProperty("from_function",
                    fromFn == null ? "?" : fromFn.getName());
            xrefs.add(x);
        }
        out.add("xrefs_to_entry", xrefs);
    }
}