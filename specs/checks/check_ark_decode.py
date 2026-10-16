"""SPEC ark-2: every entry of every archive decodes (LZSS with the prefix as size) without failure."""
import subprocess
from common import SSARK, arks, check, done

total = bad_archives = 0
for f in arks():
    r = subprocess.run([SSARK, "verify", f], capture_output=True, text=True)
    fields = dict(kv.split("=") for kv in r.stdout.split())
    total += int(fields.get("entries", 0))
    if r.returncode != 0:
        bad_archives += 1
        print("   failing archive:", f, r.stdout.strip())
check("all archives decode with 0 failures", bad_archives == 0, f"entries={total}, failing_archives={bad_archives}")
done()
