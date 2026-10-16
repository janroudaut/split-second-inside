# 08 — Dead end: finding the `r0108` / `IRDS` / `SXET` reader by their signatures

Idea: a format reader necessarily tests its signature, so the byte pattern must show up as an immediate
in `.text` or in `.rdata`.

| Search (`search_bytes`) | Area | Result |
|---|---|---|
| `ee 0f 00 00` (4078, LZSS) | `.text` | **2 occurrences**, decoder found (07) |
| `01 00 08 00` (`r0108` header) | `.text` | 0 |
| `49 52 44 53` (`IRDS`) | `.text` + `.rdata` | 0 |
| `53 58 45 54` (`SXET`) | `.text` + `.rdata` | 0 |

## Reading
Three signatures out of three absent: the game **does not check these signatures as constants**. Hypotheses
(unverified): the blocks are identified by an id/hash read from the stream and dispatched through a type
registry (home-grown reflection/serialization, consistent with the `SSNI`/`0x…` in headers), or the comparison is
done byte by byte / through a computation.

## Next leads
1. Walk down the call graph from the level loader `FUN_007c6140` to the deserializer.
2. Look for resource class name strings in `.rdata` (MSVC RTTI) and follow their references back.
3. Look for calls to the LZSS decoder (`FUN_005747c0`) to identify the stream readers, then the consumers of
   the decompressed buffers.
