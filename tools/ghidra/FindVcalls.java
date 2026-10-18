import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.*;
import ghidra.program.model.address.*;
import java.io.*;

// Args: outFile lo hi disp(hex)  — lists indirect calls `call [reg + disp]` in [lo, hi).
public class FindVcalls extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] a = getScriptArgs();
        long lo = Long.parseLong(a[1], 16), hi = Long.parseLong(a[2], 16);
        String disp = a[3];
        try (PrintWriter w = new PrintWriter(new FileWriter(a[0]))) {
            InstructionIterator it = currentProgram.getListing().getInstructions(toAddr(lo), true);
            while (it.hasNext()) {
                Instruction i = it.next();
                if (i.getAddress().getOffset() >= hi) break;
                if (!i.getMnemonicString().equals("CALL")) continue;
                String s = i.toString().toLowerCase();
                if (s.contains("+ 0x" + disp + "]") || s.contains("+0x" + disp + "]")) {
                    Function f = getFunctionContaining(i.getAddress());
                    w.println(i.getAddress() + "\t" + i + "\t" + (f == null ? "?" : f.getEntryPoint().toString()));
                }
            }
        }
    }
}
