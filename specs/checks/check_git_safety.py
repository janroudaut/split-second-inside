"""SPEC git-1: the safety-net repository stays local and never holds game data.

  - the repository exists and has at least one commit
  - no remote is configured (nothing is ever pushed)
  - no tracked file is larger than 5 MB
  - nothing under out/, tools/dds_out/ or the Ghidra project is tracked
"""
import os
import subprocess
from common import ROOT, check, done


def git(*a):
    return subprocess.run(["git", *a], cwd=ROOT, capture_output=True, text=True).stdout


check("repository has commits", int(git("rev-list", "--count", "HEAD").strip() or 0) > 0)
check("no remote configured", git("remote").strip() == "", f"remotes={git('remote').split()}")
tracked = [p for p in git("ls-files").split("\n") if p]
big = [p for p in tracked if os.path.exists(os.path.join(ROOT, p)) and os.path.getsize(os.path.join(ROOT, p)) > 5 * 1024 * 1024]
check("no tracked file over 5 MB", not big, f"files={big[:3]}")
data = [p for p in tracked if p.startswith(("out/", "tools/dds_out/", "analysis/ghidra-project/"))]
check("no game data or Ghidra project tracked", not data, f"files={data[:3]}")
done()
