# 07 — Ghidra confirms the LZSS decoder: finding an algorithm by its constant

**The question.** The `.ark` decompressor in [02](02-ark-format.md) was deduced from the data alone. Does the executable agree? The check matters because a format guessed from outputs can match every sample and still differ in an edge case (the initial ring fill was one such trap). The constraint: a 14 MB protected binary and a loader function too large to read.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here. The protection rules that bound the analysis are in [05](05-securom-and-limits.md).

## 1. The analysis the search ran on

First complete Ghidra analysis: 46,008 procedures, 25,005 strings (about 10 to 25 min, with the timeout raised to 1 h). Corrected: the exported table `analysis/functions.tsv` holds 45,679 functions (46,008 is the count reported by the analysis session; the export figure is the one pinned by `check_chapters_0_15_16_17.py`, with 100,414 call edges and 25,005 strings).

**[ctx]** Ghidra, the NSA's reverse-engineering suite, was released as open source in 2019, nine years after the game.

## 2. Method: search the constant, not the string

Working back from the `%s.Static.ark` string leads to a big 7 KB level loader (`FUN_007c6140`). Reading it would have meant understanding a large function to find a small one. Instead, the search targeted the **algorithm's characteristic constant**: 4078 = `0xFEE`, the initial write position of the ring, i.e. the bytes `ee 0f 00 00` in the code.

Only two occurrences, so two candidates. The first, `FUN_005747c0` (0x5747c0), is the decoder.

## 3. What the pseudo-code says

- resume state saved in the object (the decoder is *incremental*: it reads its stream in blocks of 0x400 bytes);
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

All of this matches exactly what had been deduced **from the data alone** ([02](02-ark-format.md)).

The initial ring fill is not done in this function (the object is presumably zeroed at construction): consistent with the `0x00` found empirically. The "presumably" is an inference **[inf]**; the function itself contains no fill.

## 4. Lessons

- Searching for an algorithm constant is faster than working back from strings when the loader is big.
- Ghidra's pseudo-code serves here as an **independent check** of a format deduced by observation.
- Each REA call returns ~3 KB of analysis metadata around the result: noisy, but useful for traceability.

## What this note settled

| Question | Answer |
|---|---|
| Where is the `.ark` decoder? | `FUN_005747c0` (0x5747c0), the first of two hits on `ee 0f 00 00` |
| Does it match the format deduced from data? | yes: ring of 4096 bytes, start 0xfee, flags `\| 0xff00`, token `b0 \| (b1 & 0xf0) << 4`, length `(b1 & 0x0f) + 3` |
| Is the decoder streaming? | yes: incremental, 0x400-byte blocks, state kept in the object |
| How many functions? | 45,679 in the export (46,008 reported by the session), 100,414 call edges, 25,005 strings |

**What is not known yet.** The second candidate for the constant was not examined in this note. Where the object holding the ring is constructed, and so the `0x00` fill, is not shown by this function alone **[?]**.
