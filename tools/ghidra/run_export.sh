#!/bin/bash
# Usage: run_export.sh — analyzes the exe once, saves the Ghidra project, exports functions/strings/calls
set -e
G=/home/jroudaut/tools/ghidra_12.1.4_PUBLIC
R=/home/jroudaut/projects/split-second
EXE="/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
mkdir -p $R/analysis/ghidra-project
MAXMEM=3G nice -n 10 $G/support/analyzeHeadless $R/analysis/ghidra-project splitsecond \
  -import "$EXE" -overwrite \
  -scriptPath $R/tools/ghidra -postScript ExportAnalysis.java $R/analysis
