# 02 — The `.ark` format

## Archive structure (read by eye on `frontendpowerplays.ark`, 106 KB)
- Header: `0x00010000`, end of table, **entry count**, `0x10`.
- Entry table at `0x18`, 20 bytes each: `flag, offset, stored_size, decompressed_size, hash`.
- Sorted by ascending hash (a hint that paid off later).
- `flag = 1`: compressed; `flag = 0`: empty entry (offset 0, size 0), very common in the big `.ark` files.

```mermaid
flowchart LR
  A[".ark"] --> H["Header (0x18 B)<br/>entry count"]
  H --> T["Table: 20 B per entry<br/>flag · offset · stored size · decomp. size · hash"]
  T --> F{flag}
  F -- "1" --> L["u32 real size<br/>+ LZSS stream"] --> D[Data]
  F -- "0, offset 0" --> V[Empty entry]
  F -- "0, offset ≠ 0" --> S["Stored uncompressed<br/>(.static.ark)"] --> D
```

## The compression
Data = `u32 decompressed_size` + stream. Visual hint: a `0xFF` byte followed by 8 ASCII characters, then a flags
byte, and so on. That points to a flag-byte LZSS (bit set = literal, LSB first).
Every entry starts with `ff 3c`: the `<` of an `<?xml`/`<Root`.

### Finding the copy token (the real work)
1. **Naive brute force** (length/distance in a 16-bit word, every layout): no sensible result. Wrong assumption: the
   distance was taken as *relative*.
2. A run of consecutive tokens `[223f][344f]…` shows byte 0 growing by 0x12 = 18 at each token while byte 1 stays
   constant: same length (18) copied from successive *absolute* positions.
3. Conclusion: the **Okumura** variant. 4096-byte ring, token `(b0 | (b1 & 0xF0) << 4, (b1 & 0x0F) + 3)`, write position starts at 4078.
4. Test: `FileVersion="1.0000000"` + `TimeLine_ID=""` on the smallest entry, correct. 21/21 entries at the right size.

### Trap: the initial ring fill
The XML files never read the initial area of the ring, so `0x20` (classic Okumura) or `0x00` give the same
result. On `seclusion.ark` (binary) the output was full of spaces, so the fill is `0x00`. Fixed.

Implementation: `ssark/src/lib.rs` (`lzss`, `read_entry`).

## Additions (found while extending extraction to all 42 archives)
- **Flag 0**: depending on the archive, either an **empty** entry (offset 0, size 0: the common case in
  `*powerplays.ark`) or data **stored uncompressed** (the case in `.static.ark`). `ssark::decode` just copies the
  stored range.
- **Decompressed size**: the 4-byte prefix of the compressed data is authoritative. In `.stream.ark`, both size
  fields of the table hold the **stored** size; trusting the table there causes decoding failures
  (see mistake no. 20).
- **Archive families**: global (`data/`), per-level powerplays, level `NAME.ark`, `NAME.static.ark`,
  `NAME.stream.ark` (see `docs/15`, section 3).
