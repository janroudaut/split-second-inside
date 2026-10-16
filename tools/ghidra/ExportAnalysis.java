import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.address.*;
import ghidra.program.util.DefinedDataIterator;
import java.io.*;

public class ExportAnalysis extends GhidraScript {
    @Override
    public void run() throws Exception {
        String dir = getScriptArgs()[0];
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(dir + "/functions.tsv")))) {
            w.println("address\tname\tsize\tcalls_to");
            for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
                int callers = 0;
                for (Reference r : getReferencesTo(f.getEntryPoint())) if (r.getReferenceType().isCall()) callers++;
                w.println(f.getEntryPoint() + "\t" + f.getName() + "\t" + f.getBody().getNumAddresses() + "\t" + callers);
            }
        }
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(dir + "/strings.tsv")))) {
            w.println("address\tvalue\tref_functions");
            for (Data d : currentProgram.getListing().getDefinedData(true)) {
                if (!d.hasStringValue()) continue;
                StringBuilder fs = new StringBuilder();
                for (Reference r : getReferencesTo(d.getAddress())) {
                    Function f = getFunctionContaining(r.getFromAddress());
                    if (f != null) { if (fs.length() > 0) fs.append(','); fs.append(f.getEntryPoint()); }
                }
                String v = String.valueOf(d.getValue()).replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r");
                w.println(d.getAddress() + "\t" + v + "\t" + fs);
            }
        }
        try (PrintWriter w = new PrintWriter(new BufferedWriter(new FileWriter(dir + "/calls.tsv")))) {
            w.println("from_function\tto_function");
            for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
                for (Function c : f.getCalledFunctions(monitor)) w.println(f.getEntryPoint() + "\t" + c.getEntryPoint());
            }
        }
        println("export done");
    }
}
