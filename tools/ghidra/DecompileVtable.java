import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.address.*;
import java.io.*;

// Args: outFile maxSlots className... (e.g. Frontend::cMainMenu). Decompiles every function of the class vftable.
public class DecompileVtable extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] a = getScriptArgs();
        int max = Integer.parseInt(a[1]);
        DecompInterface di = new DecompInterface();
        di.openProgram(currentProgram);
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(a[0])))) {
            for (int k = 2; k < a.length; k++) {
                String cls = a[k];
                SymbolIterator it = currentProgram.getSymbolTable().getSymbolIterator("vftable", true);
                boolean found = false;
                while (it.hasNext()) {
                    Symbol s = it.next();
                    if (!s.getParentNamespace().getName(true).equals(cls)) continue;
                    found = true;
                    w.println("// ##### " + cls + " vftable @ " + s.getAddress());
                    Address p = s.getAddress();
                    for (int i = 0; i < max; i++) {
                        Address t = toAddr(currentProgram.getMemory().getInt(p.add(4 * i)) & 0xffffffffL);
                        Function f = getFunctionAt(t);
                        if (f == null) break;
                        w.println("// ==== slot " + i + " " + f.getName() + " @ " + t);
                        DecompileResults r = di.decompileFunction(f, 60, monitor);
                        w.println(r.decompileCompleted() ? r.getDecompiledFunction().getC() : "// failed");
                    }
                }
                if (!found) w.println("// no vftable for " + cls);
            }
        }
    }
}
