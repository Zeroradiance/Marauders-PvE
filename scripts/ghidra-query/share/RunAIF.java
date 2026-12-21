//@category CraftAnything.Query
// Runs Ghidra's prototype "Aggressive Instruction Finder" analyzer (the hidden-code
// hunt that CraftAnythingFastAnalysis skips) over the executable memory blocks of
// an already-analysed program, then diffs the function listing to report what it found.
//
// WARNING: the analyzer WRITES new code/disassembly into the DB. Run it against a
// COPY of the project, never the only copy.
//
// Params via env CRAFT_AIF_PARAMS (JSON file): {"out": "/abs/path.json"}
// Report JSON: block inventory, before/after function+instruction counts,
// full list of newly-created functions (entry/name/size).
import ghidra.app.script.GhidraScript;
import ghidra.app.plugin.prototype.analysis.AggressiveInstructionFinderAnalyzer;
import ghidra.app.util.importer.MessageLog;
import ghidra.framework.options.Options;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionManager;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.Program;
import ghidra.program.model.mem.MemoryBlock;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.Set;

public class RunAIF extends GhidraScript {

    @Override
    protected void run() throws Exception {
        String paramsPath = System.getenv("CRAFT_AIF_PARAMS");
        if (paramsPath == null) {
            printerr("CRAFT_AIF_PARAMS not set");
            return;
        }
        JsonObject params =
                JsonParser.parseString(Files.readString(Path.of(paramsPath))).getAsJsonObject();
        String outPath = params.get("out").getAsString();

        Program program = currentProgram;
        FunctionManager fm = program.getFunctionManager();

        // 1. inventory memory blocks; collect the executable region(s).
        // NOTE: this PE's .xtext block is NOT flagged executable (PE characteristic
        // quirk) even though it contains real functions (FUN_144040de0, FUN_144043c08,
        // FUN_14408c938, ...). Force it executable here (scratch-DB only) so AIF
        // covers it too. Pure-data blocks (.rdata/.reloc/...) stay out of scope by
        // design: AIF-on-data is the documented "flood of bad code" failure mode,
        // and those blocks are already fully characterized as data by the analysis.
        JsonArray blockInfo = new JsonArray();
        AddressSet execSet = new AddressSet();
        boolean forcedXtext = false;
        for (MemoryBlock b : program.getMemory().getBlocks()) {
            boolean origExec = b.isExecute();
            boolean exec = origExec;
            if (!origExec && ".xtext".equals(b.getName())) {
                b.setExecute(true);
                exec = true;
                forcedXtext = true;
            }
            JsonObject bi = new JsonObject();
            bi.addProperty("name", b.getName());
            bi.addProperty("start", b.getStart().toString());
            bi.addProperty("end", b.getEnd().toString());
            bi.addProperty("size", b.getSize());
            bi.addProperty("executable", origExec);
            bi.addProperty("exec_forced_by_script", exec && !origExec);
            bi.addProperty("read", b.isRead());
            bi.addProperty("write", b.isWrite());
            blockInfo.add(bi);
            if (exec) {
                execSet.add(b.getStart(), b.getEnd());
            }
        }
        println("RunAIF: executable addresses in scope: " + execSet.getNumAddresses()
                + " (xtext_forced=" + forcedXtext + ")");

        // 2. snapshot BEFORE
        long beforeFuncs = fm.getFunctionCount();
        long beforeInstrs = program.getListing().getNumInstructions();
        Set<String> beforeEntries = new HashSet<>();
        for (Function f : fm.getFunctions(true)) {
            beforeEntries.add(f.getEntryPoint().toString());
        }
        println("RunAIF: before funcs=" + beforeFuncs + " instrs=" + beforeInstrs);

        // 3. run the analyzer over the executable region(s).
        // Options: register the analyzer's own defaults, then sync them into its
        // fields (same wiring the analysis scheduler uses), so added() runs with
        // deterministic settings (hashing on, bookmarks off).
        AggressiveInstructionFinderAnalyzer aif = new AggressiveInstructionFinderAnalyzer();
        Options analysisProps = program.getOptions(Program.ANALYSIS_PROPERTIES);
        Options aifOpts = analysisProps.getOptions("AggressiveInstructionFinder");
        aif.registerOptions(aifOpts, program);
        aif.optionsChanged(aifOpts, program);
        MessageLog log = new MessageLog();
        long t0 = System.currentTimeMillis();
        boolean ran = false;
        String err = null;
        try {
            ran = aif.added(program, execSet, monitor, log);
        } catch (Throwable t) {
            err = String.valueOf(t);
            println("RunAIF: analyzer threw: " + t);
            t.printStackTrace();
        }
        long secs = (System.currentTimeMillis() - t0) / 1000;
        println("RunAIF: analyzer done ran=" + ran + " elapsed=" + secs + "s msgs=" + log.hasMessages());

        // 4. snapshot AFTER + diff
        long afterFuncs = fm.getFunctionCount();
        long afterInstrs = program.getListing().getNumInstructions();
        JsonArray newFns = new JsonArray();
        for (Function f : fm.getFunctions(true)) {
            String e = f.getEntryPoint().toString();
            if (!beforeEntries.contains(e)) {
                JsonObject nf = new JsonObject();
                nf.addProperty("entry", e);
                nf.addProperty("name", f.getName());
                nf.addProperty("size", f.getBody().getNumAddresses());
                newFns.add(nf);
            }
        }

        // 5. orphan-instruction probe: instructions belonging to NO function.
        // This characterizes any disassembly AIF leaves behind (e.g. the +3
        // instruction residue) and any other isolated code in the executable scope.
        long orphanTotal = 0;
        JsonArray orphanSample = new JsonArray();
        try {
            for (Instruction instr : program.getListing().getInstructions(execSet, true)) {
                if (fm.getFunctionContaining(instr.getAddress()) == null) {
                    orphanTotal++;
                    if (orphanSample.size() < 50) {
                        JsonObject o = new JsonObject();
                        o.addProperty("addr", instr.getAddress().toString());
                        o.addProperty("text", instr.toString());
                        orphanSample.add(o);
                    }
                }
            }
        } catch (Throwable t) {
            println("RunAIF: orphan probe failed: " + t);
        }
        println("RunAIF: orphan instructions (no function): " + orphanTotal);

        // 6. report
        JsonObject root = new JsonObject();
        root.addProperty("program", program.getName());
        root.addProperty("analyzer", aif.getName());
        root.addProperty("ran", ran);
        root.addProperty("error", err);
        root.addProperty("elapsed_s", secs);
        root.addProperty("xtext_forced_executable", forcedXtext);
        root.addProperty("functions_before", beforeFuncs);
        root.addProperty("functions_after", afterFuncs);
        root.addProperty("instructions_before", beforeInstrs);
        root.addProperty("instructions_after", afterInstrs);
        root.addProperty("new_instructions", afterInstrs - beforeInstrs);
        root.addProperty("analyzer_had_messages", log.hasMessages());
        root.addProperty("orphan_instructions_total", orphanTotal);
        root.add("orphan_instructions_sample", orphanSample);
        root.add("blocks", blockInfo);
        root.add("new_functions", newFns);
        Files.writeString(Path.of(outPath), root.toString());
        println("RunAIF: WROTE " + outPath
                + " | new_functions=" + newFns.size()
                + " | new_instructions=" + (afterInstrs - beforeInstrs)
                + " | elapsed=" + secs + "s");
    }
}