# 10 — Not rerunning Ghidra every time: a saved project and three text tables

**The constraint.** Every opening of the executable in Ghidra costs about 10 to 25 minutes **[obs]** ([06](06-rea-and-ghidra.md), [07](07-ghidra-confirms-lzss.md)), and the work is made of many small questions: who calls this address, which functions reference this string. The user asked for the analyses to be exported so that none of them waits on a reanalysis. The question of this note: **what can be persisted, and in what form do later questions cost seconds instead of minutes?**

> Provenance: written by Claude under human direction. Tags: **[obs]** observed, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Scripts are in `tools/ghidra/` and `tools/q.py`; the numbers of the first full analysis are in [07](07-ghidra-confirms-lzss.md).

## 1. What REA can export is evidence, not the analysis

On the REA side, `export_evidence_bundle` exports the **evidence**, meaning the results of the calls already made, and not the analysis database **[obs]**. It was run: `analysis/rea-evidence.json` holds 13 records and weighs 60 KB. That is useful for rereading and citing, not for avoiding a reanalysis.

The reverse direction exists: a snapshot can be imported at opening (`snapshot_path`). No command to *produce* a snapshot was found **[obs]**, so the route through REA alone is closed.

## 2. The alternative: a persistent Ghidra project plus text exports

`tools/ghidra/run_export.sh` runs `analyzeHeadless` once, **saves the project** in `analysis/ghidra-project/`, and runs `ExportAnalysis.java`, which writes three tables:

| File | Content |
|---|---|
| `analysis/functions.tsv` | address, name, size, incoming call count |
| `analysis/strings.tsv` | address, value, functions that reference it |
| `analysis/calls.tsv` | call-graph edges |

`tools/ghidra/DecompileList.java` then decompiles a list of addresses on demand from the saved project (`-process -noanalysis`), without reanalysing.

```mermaid
flowchart LR
  EXE[SplitSecond.exe] -->|"analyzeHeadless<br/>once only, nice 10, 3 GB"| P[("analysis/ghidra-project/")]
  P -->|ExportAnalysis.java| TSV["functions.tsv<br/>strings.tsv<br/>calls.tsv"]
  P -->|"DecompileList.java<br/>-noanalysis"| DEC[Pseudo-code on demand]
  TSV --> Q["tools/q.py<br/>queries in seconds"]
```

The split is by cost. A plain-text table is queried in seconds with `tools/q.py` and needs no Ghidra at all. Pseudo-code is expensive, so it is produced only for the addresses a question needs, from a project that is already analysed.

## 3. The export run is sized for a shared machine

The run uses low priority (`nice 10`) and is capped at 3 GB (`MAXMEM=3G`), because the machine had only 5 GB available with the REA session already open **[obs]**. **[inf]** On a machine of that size, one headless analysis at normal priority and an open interactive session would have competed for the same memory.

The numbers this export produced for the first full analysis are in [07](07-ghidra-confirms-lzss.md): 45,679 functions in `functions.tsv`, 25,005 strings and 100,414 call edges (`check_chapters_0_15_16_17.py`). The saved project is regenerable in about 8 minutes ([14](14-supervisor.md)), which is why it is not tracked in git.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can REA export the analysis database? | no: `export_evidence_bundle` exports evidence only (13 records, 60 KB) | **[obs]** |
| Can REA produce a snapshot? | no command found; importing one exists | **[obs]** |
| What replaces a reanalysis? | a saved Ghidra project, three TSV tables, decompilation on demand | decision |
| Under what limits does the export run? | `nice 10`, `MAXMEM=3G`, 5 GB available | **[obs]** |

**What is not known yet.** Whether a newer REA release adds a snapshot-producing command; what share of the 8-minute regeneration time is Ghidra's analysis and what share is the export; how the tables compare in coverage with a fresh interactive analysis, which this note does not measure.
