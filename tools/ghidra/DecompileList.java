import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import java.io.*;
import java.nio.file.*;

public class DecompileList extends GhidraScript {
    @Override
    public void run() throws Exception {
        String listFile = getScriptArgs()[0], outFile = getScriptArgs()[1];
        DecompInterface di = new DecompInterface();
        di.openProgram(currentProgram);
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(outFile)))) {
            for (String a : Files.readAllLines(Paths.get(listFile))) {
                a = a.trim(); if (a.isEmpty()) continue;
                Function f = getFunctionAt(toAddr(a));
                if (f == null) { w.println("// " + a + ": no function\n"); continue; }
                DecompileResults r = di.decompileFunction(f, 60, monitor);
                w.println("// ==== " + f.getName() + " @ " + a);
                w.println(r.decompileCompleted() ? r.getDecompiledFunction().getC() : "// decompile failed: " + r.getErrorMessage());
            }
        }
    }
}
