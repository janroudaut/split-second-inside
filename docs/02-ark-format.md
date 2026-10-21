# 02 — The `.ark` format: a 20-byte table and a 1989 compressor, recovered from the bytes alone

**The question.** With no source code and no documentation, how do you open the container that holds the game's data? The only inputs are the files themselves and the knowledge of what 2010 game archives usually look like. The smallest archive (`frontendpowerplays.ark`, 106 KB) is small enough to read by eye, so the analysis starts there.

> Provenance: written by Claude under human direction. Tags: measured, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here. The format was deduced from the data first; [07](07-ghidra-confirms-lzss.md) later checked it against the executable. The archive families are described in `docs/15` (section 3), the full reading in [chapter 2](review/02-data-and-archives.md).

## 1. The container: a header and a hash-sorted table

Read by eye on `frontendpowerplays.ark` (106 KB):

- Header: `0x00010000`, end of table, **entry count**, `0x10`.
- Entry table at `0x18`, 20 bytes per entry: `flag, offset, stored_size, decompressed_size, hash`.
- The table is sorted by ascending hash. That looked like a detail at the time and paid off later, when names had to be recovered from hashes ([03](03-names-and-hashes.md)).
- `flag = 1`: the entry is compressed. `flag = 0`: empty entry (offset 0, size 0), very common in the big `.ark` files.

There is no file name anywhere in the table: an entry is addressed by its hash only. **[ctx]** Keying resources by a precomputed hash instead of storing path strings was a common way to keep lookups cheap and tables small in console-era engines. **[inf]** The format was built for fast loading by hash, not for being browsed.

```mermaid
flowchart LR
  A[".ark"] --> H["Header (0x18 B)<br/>entry count"]
  H --> T["Table: 20 B per entry<br/>flag · offset · stored size · decomp. size · hash"]
  T --> F{flag}
  F -- "1" --> L["u32 real size<br/>+ LZSS stream"] --> D[Data]
  F -- "0, offset 0" --> V[Empty entry]
  F -- "0, offset ≠ 0" --> S["Stored uncompressed<br/>(.static.ark)"] --> D
```

## 2. The compression: recognised by eye, then pinned by arithmetic

A compressed entry is a `u32 decompressed_size` followed by a stream. The visual hint is a `0xFF` byte followed by 8 ASCII characters, then a flags byte, and so on. That points to a flag-byte LZSS (bit set = literal, LSB first) **[inf]**. Every entry starts with `ff 3c`: the `<` of an `<?xml`/`<Root`.

The family is easy to guess. The copy token is the hard part, because a flag-byte LZSS has no fixed token layout.

### Finding the copy token (the real work)

1. **Naive brute force** (length and distance packed in a 16-bit word, every layout): no sensible result. The wrong assumption was that the distance is *relative*.
2. A run of consecutive tokens `[223f][344f]…` shows byte 0 growing by 0x12 = 18 at each token while byte 1 stays constant. Same length (18), copied from successive *absolute* positions in a buffer.
3. Conclusion: the **Okumura** variant. 4096-byte ring, token `(b0 | (b1 & 0xF0) << 4, (b1 & 0x0F) + 3)`, write position starts at 4078.
4. Test: `FileVersion="1.0000000"` + `TimeLine_ID=""` on the smallest entry, correct. 21/21 entries at the right size.

**[ctx]** The 4096-byte ring with a write position starting at 4078 (`0xFEE`) is the layout of Haruhiko Okumura's 1989 `LZSS.C`, a public-domain reference that many game engines reused. **[inf]** The team did not design a compressor: it linked a well-known one, which is why the format could be guessed from a hexdump at all.

### Trap: the initial ring fill

The XML files never read the initial area of the ring, so `0x20` (classic Okumura) or `0x00` give the same result. On `seclusion.ark` (binary) the output was full of spaces, so the fill is `0x00`. Fixed.

**Try it.** Type any text: it is compressed with the game's scheme (4,096-byte ring, zero-filled, write position 4,078), then the decoder is replayed one item at a time. The first back-reference of a text that repeats itself points at ring position 4,078, the slot of its first byte.

<div data-widget="lzss"></div>

Implementation: `ssark/src/lib.rs` (`lzss`, `read_entry`).

## 3. Additions found while extending extraction to all 42 archives

The first reading came from one small archive; the other 41 corrected it in three places.

- **Flag 0** means two different things depending on the archive. It is either an **empty** entry (offset 0, size 0: the common case in `*powerplays.ark`) or data **stored uncompressed** (the case in `.static.ark`). `ssark::decode` just copies the stored range.
- **Decompressed size.** The 4-byte prefix of the compressed data is authoritative. In `.stream.ark`, both size fields of the table hold the **stored** size; trusting the table there causes decoding failures (see mistake no. 20).
- **Archive families.** Global (`data/`), per-level powerplays, level `NAME.ark`, `NAME.static.ark`, `NAME.stream.ark` (see `docs/15`, section 3).

## What this note settled

| Question | Answer |
|---|---|
| What is an entry? | 20 bytes: `flag, offset, stored_size, decompressed_size, hash`, sorted by hash | |
| How is data compressed? | Okumura LZSS: 4096-byte ring, write position 4078, token `(b0 \| (b1 & 0xF0) << 4, (b1 & 0x0F) + 3)` | |
| What is the initial ring fill? | `0x00` (seen on `seclusion.ark`) | |
| What does `flag = 0` mean? | empty entry, or data stored uncompressed (`.static.ark`) | |
| Which size field can be trusted? | the 4-byte prefix of the data, not the table | |

**What is not known yet.** The table carries no names, so what each hash stands for is the subject of [03](03-names-and-hashes.md). Why `.static.ark` stores data raw and `.stream.ark` repeats the stored size in both size fields is not explained by the files; `docs/15` describes the families.
