// @category Marauders
// @description Find byte patterns (ASCII + UTF-16LE) in the program image, follow two hops of
//              references (string -> pointer table -> code), dump table qwords, and decompile
//              the referencing/handler functions. Params via env:
//              SHOP_XREF_TARGETS (comma-separated), SHOP_XREF_OUT (file path).
// @author Zeroradiance
// @keybinding
// @menupath
// @toolbar
//

import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionManager;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.ReferenceIterator;
import ghidra.program.model.symbol.ReferenceManager;

import java.io.FileWriter;
import java.io.PrintWriter;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public class XrefStrings extends GhidraScript {

    private static byte[] ascii(String s) {
        byte[] b = new byte[s.length()];
        for (int i = 0; i < s.length(); i++) b[i] = (byte) s.charAt(i);
        return b;
    }

    private static byte[] utf16le(String s) {
        byte[] b = new byte[s.length() * 2];
        for (int i = 0; i < s.length(); i++) {
            b[i * 2] = (byte) (s.charAt(i) & 0xff);
            b[i * 2 + 1] = 0;
        }
        return b;
    }

    private static List<Integer> indexOfAll(byte[] hay, byte[] needle) {
        List<Integer> out = new ArrayList<>();
        if (needle.length == 0 || hay.length < needle.length) return out;
        outer:
        for (int i = 0; i <= hay.length - needle.length; i++) {
            for (int j = 0; j < needle.length; j++) {
                if (hay[i + j] != needle[j]) continue outer;
            }
            out.add(i);
        }
        return out;
    }

    private Memory mem;
    private FunctionManager fm;
    private ReferenceManager rm;
    private DecompInterface dcom;
    private final Set<Long> doneFuncs = new LinkedHashSet<>();
    private PrintWriter out;

    private void decompOf(Function f) {
        long key = f.getEntryPoint().getOffset();
        if (!doneFuncs.add(key)) {
            out.println("    (decomp already dumped for this fn)");
            return;
        }
        out.println("  ---- DECOMP " + f.getName() + " @ " + f.getEntryPoint()
                + " size=" + f.getBody().getNumAddresses());
        try {
            DecompileResults res = dcom.decompileFunction(f, 120, monitor);
            if (res.decompileCompleted()) {
                out.println(res.getDecompiledFunction().getC());
            } else {
                out.println("  (decompile failed: " + res.getErrorMessage() + ")");
            }
        } catch (Throwable e) {
            out.println("  (decompile threw: " + e.getMessage() + ")");
        }
    }

    private void dumpQwords(Address a, int count) {
        try {
            byte[] b = new byte[count * 8];
            mem.getBytes(a, b);
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < count; i++) {
                long v = 0;
                for (int j = 7; j >= 0; j--) v = (v << 8) | (b[i * 8 + j] & 0xff);
                sb.append(String.format("%016x ", v));
            }
            out.println("    qwords@" + a + ": " + sb);
            for (int i = 0; i < count; i++) {
                long v = 0;
                for (int j = 7; j >= 0; j--) v = (v << 8) | (b[i * 8 + j] & 0xff);
                if (v > 0x140000000L && v < 0x150000000L) {
                    Address cand = toAddress(v - 0x140000000L);
                    Function f = cand == null ? null : fm.getFunctionAt(cand);
                    out.println("      qword[" + i + "] -> code-candidate " + v
                            + (f == null ? " (no fn)" : " fn=" + f.getName()));
                    if (f != null) decompOf(f);
                }
            }
        } catch (Throwable e) {
            out.println("    (qword dump failed: " + e.getMessage() + ")");
        }
    }

    @Override
    public void run() throws Exception {
        String targetsEnv = System.getenv("SHOP_XREF_TARGETS");
        String outEnv = System.getenv("SHOP_XREF_OUT");
        if (targetsEnv == null || outEnv == null) {
            println("XrefStrings: set SHOP_XREF_TARGETS and SHOP_XREF_OUT");
            return;
        }
        String[] targets = targetsEnv.split(",");
        out = new PrintWriter(new FileWriter(outEnv));

        Map<String, List<Long>> hits = new LinkedHashMap<>();
        for (String t : targets) hits.put(t, new ArrayList<>());

        mem = currentProgram.getMemory();
        MemoryBlock[] blocks = mem.getBlocks();
        for (MemoryBlock b : blocks) {
            if (!b.isLoaded()) continue;
            byte[] buf;
            try {
                buf = new byte[(int) b.getSize()];
                mem.getBytes(b.getStart(), buf);
            } catch (Throwable e) {
                continue;
            }
            for (String t : targets) {
                for (int off : indexOfAll(buf, ascii(t))) {
                    hits.get(t).add(b.getStart().getOffset() + off);
                }
                for (int off : indexOfAll(buf, utf16le(t))) {
                    hits.get(t).add(b.getStart().getOffset() + off);
                }
            }
        }

        fm = currentProgram.getFunctionManager();
        rm = currentProgram.getReferenceManager();
        dcom = new DecompInterface();
        dcom.setOptions(new DecompileOptions());
        dcom.openProgram(currentProgram);

        for (String t : targets) {
            List<Long> hs = hits.get(t);
            out.println("== TARGET " + t + " : " + hs.size() + " byte hits");
            for (Long off : hs) {
                Address a = toAddress(off);
                if (a == null) continue;
                List<Reference> refs = new ArrayList<>();
                try {
                    ReferenceIterator it = rm.getReferencesTo(a);
                    while (it.hasNext()) refs.add(it.next());
                } catch (Throwable e) {
                    continue;
                }
                out.println("  str@" + a + " refs=" + refs.size());
                for (Reference r : refs) {
                    Address from = r.getFromAddress();
                    Function f = fm.getFunctionContaining(from);
                    out.println("    hop1 ref from " + from + " refType=" + r.getReferenceType()
                            + " fn=" + (f == null ? "none" : f.getName() + "@" + f.getEntryPoint()));
                    if (f != null) {
                        decompOf(f);
                        continue;
                    }
                    dumpQwords(from, 8);
                    // hop 2: who references this pointer-table slot?
                    List<Reference> refs2 = new ArrayList<>();
                    try {
                        ReferenceIterator it = rm.getReferencesTo(from);
                        while (it.hasNext()) refs2.add(it.next());
                    } catch (Throwable e) {
                        continue;
                    }
                    for (Reference r2 : refs2) {
                        Address from2 = r2.getFromAddress();
                        Function f2 = fm.getFunctionContaining(from2);
                        out.println("    hop2 ref from " + from2 + " refType=" + r2.getReferenceType()
                                + " fn=" + (f2 == null ? "none" : f2.getName() + "@" + f2.getEntryPoint()));
                        if (f2 != null) decompOf(f2);
                    }
                }
            }
        }
        dcom.dispose();
        out.flush();
        out.close();
        println("XrefStrings done -> " + outEnv);
    }

    private Address toAddress(long offset) {
        MemoryBlock[] blocks = mem.getBlocks();
        for (MemoryBlock b : blocks) {
            long end = b.getStart().getOffset() + b.getSize();
            if (offset >= b.getStart().getOffset() && offset < end) {
                return b.getStart().add(offset - b.getStart().getOffset());
            }
        }
        return null;
    }
}