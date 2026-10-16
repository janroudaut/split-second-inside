#!/bin/bash
# Quick status: analysis files, processes, recent activity. No side effects.
R=/home/jroudaut/projects/split-second
echo "== $(date '+%F %T')"
for f in functions.tsv strings.tsv calls.tsv rtti-all.txt physics-vtables.tsv rea-evidence.json; do
  [ -f $R/analysis/$f ] && echo "ok   analysis/$f ($(wc -l < $R/analysis/$f) lignes)" || echo "MANQUE analysis/$f"
done
[ -d $R/analysis/ghidra-project/splitsecond.rep ] && echo "ok   projet Ghidra sauvegardé" || echo "MANQUE projet Ghidra"
echo "JVM Ghidra actives (session REA + éventuel headless): $(pgrep -f '[G]hidraClassLoader' | wc -l)"
echo "disque libre: $(df -h $R | awk 'NR==2{print $4}') ; mémoire dispo: $(free -g | awk 'NR==2{print $7}') Go"
echo "dernière modif docs: $(ls -t $R/docs/*.md | head -1 | xargs stat -c '%y %n' | cut -c1-19,36-)"
echo "backlog:"; grep -E '^\| T[0-9]+' $R/SUPERVISOR.md | awk -F'|' '{printf "  %s %s [%s]\n",$2,substr($3,1,60),$4}'
[ -s $R/docs/QUESTIONS.md ] && echo "questions en attente: $(grep -c '^- ' $R/docs/QUESTIONS.md)"
