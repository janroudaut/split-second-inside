# 10 — Not rerunning Ghidra every time

User request: export the analyses to avoid rerunning Ghidra (≈ 10–25 min at each opening).

## What exists on the REA side
- `export_evidence_bundle`: exports the **evidence** (results of the calls already made), not the analysis
  database. Done: `analysis/rea-evidence.json` (13 records, 60 KB). Useful for rereading/citing, not for avoiding
  reanalysis. Importing a snapshot at opening exists (`snapshot_path`), but no command to *produce* a snapshot was
  found.

## The alternative: a persistent Ghidra project + text exports
`tools/ghidra/run_export.sh` runs `analyzeHeadless` once, **saves the project** in
`analysis/ghidra-project/` and runs `ExportAnalysis.java`, which writes:
- `analysis/functions.tsv` (address, name, size, incoming call count),
- `analysis/strings.tsv` (address, value, functions that reference it),
- `analysis/calls.tsv` (call graph edges).
`tools/ghidra/DecompileList.java` decompiles a list of addresses on demand from the saved project
(`-process -noanalysis`), without reanalysing.
```mermaid
flowchart LR
  EXE[SplitSecond.exe] -->|"analyzeHeadless<br/>once only, nice 10, 3 GB"| P[("analysis/ghidra-project/")]
  P -->|ExportAnalysis.java| TSV["functions.tsv<br/>strings.tsv<br/>calls.tsv"]
  P -->|"DecompileList.java<br/>-noanalysis"| DEC[Pseudo-code on demand]
  TSV --> Q["tools/q.py<br/>queries in seconds"]
```

Run at low priority (`nice 10`) and capped at 3 GB (`MAXMEM=3G`), because the machine had only 5 GB available
with the REA session already open.
