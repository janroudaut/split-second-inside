# 08 — Dead end: a format reader should test its signature, and this one does not

**The question.** The `.ark` container is decoded and the decoder is found ([07](07-ghidra-confirms-lzss.md)). The next step toward the consumers of the data is to find the code that reads the three model and material formats: `r0108`, `IRDS` and `SXET`. With no source, no symbols and a 45,679-function export, the cheapest way in looked like a byte search: a reader must check its format signature, so the signature should appear as an immediate in `.text` or as a constant in `.rdata`.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured on the file or observed in a command output (a named check locks it; otherwise it is a session observation), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The formats themselves are in [17](17-irds-r0108-formats.md); what replaced this approach is [09](09-rtti-and-ark-classes.md).

## 1. The search and its result

The tool is `search_bytes` (REA, see [06](06-rea-and-ghidra.md)), run on the executable's sections. The first row is a control: the same method does find a constant when the code has one.

| Search (`search_bytes`) | Area | Result |
|---|---|---|
| `ee 0f 00 00` (4078, LZSS) | `.text` | **2 occurrences**, decoder found ([07](07-ghidra-confirms-lzss.md)) **[obs]** |
| `01 00 08 00` (`r0108` header) | `.text` | 0 **[obs]** |
| `49 52 44 53` (`IRDS`) | `.text` + `.rdata` | 0 **[obs]** |
| `53 58 45 54` (`SXET`) | `.text` + `.rdata` | 0 **[obs]** |

## 2. Three absences out of three: the signatures are not checked as constants

The LZSS constant is found, the three format signatures are not. Three signatures out of three are absent, so the game **does not check these signatures as constants** **[obs]**. The later architecture note keeps this as a settled fact: no format signature (`IRDS`, `SXET`, ...) is tested as a constant in the executable, and the resource readers are not identified by their magic numbers ([15](15-original-game-architecture.md) §2).

Why, then? Two hypotheses, both unverified **[?]**:

- The blocks are identified by an id or hash read from the stream and dispatched through a type registry: home-grown reflection or serialization, which would be consistent with the `SSNI` and `0x…` values seen in the headers **[inf]**.
- The comparison is done byte by byte or through a computation, so no four-byte constant ever exists in the code.

**[ctx?]** A console-first engine of that period commonly carried its own reflection and serialization layer rather than a standard one, because C++ of the time offered none beyond RTTI. This is context for the first hypothesis, not evidence for it.

## 3. The leads that followed

The note ended with three leads, in this order:

1. Walk down the call graph from the level loader `FUN_007c6140` to the deserializer.
2. Look for resource class name strings in `.rdata` (MSVC RTTI) and follow their references back.
3. Look for calls to the LZSS decoder (`FUN_005747c0`) to identify the stream readers, then the consumers of the decompressed buffers.

Lead 2 is the one that was taken: [09](09-rtti-and-ark-classes.md) works down from the classes instead of up from the decoder, which is a virtual method of a generic stream class with thousands of callers.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Does the executable test the `r0108`, `IRDS` or `SXET` signature as a constant? | no: 0 occurrences in `.text` and `.rdata` (`r0108`: `.text` only) | **[obs]** |
| Does the method work at all? | yes: the LZSS constant `ee 0f 00 00` gives 2 hits and the decoder | **[obs]** |
| How does the reader identify a block? | an id or hash through a type registry, or an indirect comparison | **[?]** |

**What is not known yet.** How the readers actually recognise a block; the `RDHS` signature was not searched in this note; whether the `01 00 08 00` header, searched in `.text` only, appears in `.rdata`.
