#!/bin/bash
# Usage: run_script.sh Script.java [args...] — runs a script on the saved project, without re-analysis
G=/home/jroudaut/tools/ghidra_12.1.4_PUBLIC
R=/home/jroudaut/projects/split-second
S=$1; shift
MAXMEM=3G nice -n 10 $G/support/analyzeHeadless $R/analysis/ghidra-project splitsecond \
  -process SplitSecond.exe -noanalysis -readOnly \
  -scriptPath $R/tools/ghidra -postScript "$S" "$@"
