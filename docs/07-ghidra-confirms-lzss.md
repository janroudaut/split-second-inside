# 07 — Ghidra confirms the LZSS decoder

First complete Ghidra analysis: 46,008 procedures, 25,005 strings (≈ 10–25 min, with the timeout raised to 1 h). Corrected: the exported table `analysis/functions.tsv` holds 45,679 functions (46,008 is the count reported by the analysis session; the export figure is the one pinned by `check_chapters_0_15_16_17.py`, with 100,414 call edges and 25,005 strings).

## Method for finding the decoder
Working back from the `%s.Static.ark` string leads to a big 7 KB level loader (`FUN_007c6140`). Instead, the search
targeted the **algorithm's characteristic constant**: 4078 = `0xFEE`, i.e. the bytes `ee 0f 00 00` in the code.
Only two occurrences, so two candidates; the first, `FUN_005747c0` (0x5747c0), is the decoder.

## What the pseudo-code says (summary)
- resume state saved in the object (the decoder is *incremental*, it reads its stream in blocks of 0x400 bytes);
- initial write position `0xfee`; 4096-byte ring (`& 0xfff`);
- flags byte reloaded with `| 0xff00` (sentinel to count 8 bits), bit 1 = literal;
- token: `pos = b0 | (b1 & 0xf0) << 4`, copy of `(b1 & 0x0f) + 3` bytes from the ring.

```mermaid
flowchart TD
  R["Read a flags byte<br/>flags = byte | 0xFF00"] --> B{"bit 0 of flags"}
  B -- "1: literal" --> Lit["copy 1 byte<br/>to output and ring[pos]"]
  B -- "0: token b0 b1" --> Tok["src = b0 | (b1 & 0xF0) #lt;#lt; 4<br/>len = (b1 & 0x0F) + 3"]
  Tok --> Copy["copy len bytes from ring[src]<br/>(indices & 0xFFF)"]
  Lit --> N{"flags >>= 1<br/>sentinel used up?"}
  Copy --> N
  N -- no --> B
  N -- yes --> R
```

All of this matches exactly what had been deduced **from the data alone** (02-ark-format.md).
The initial ring fill is not done in this function (the object is presumably zeroed at construction):
consistent with the `0x00` found empirically.

## Lessons
- Searching for an algorithm constant is faster than working back from strings when the loader is big.
- Ghidra's pseudo-code serves here as an **independent check** of a format deduced by observation.
- Each REA call returns ~3 KB of analysis metadata around the result: noisy, but useful for traceability.
