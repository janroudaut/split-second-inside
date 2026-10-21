# 05 — SecuROM and the self-imposed limits: how much of a protected executable can you read, and what do you refuse to do?

**The constraint.** The retail executable is wrapped in a copy-protection layer, and the project has no source code. There are two ways in: read the file as it sits on disk, or let it run, let the wrapper decrypt it in memory and dump the result. This note records which of the two was open, why only one was used, and where the project's own rule wavered before it settled.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured on the file or observed in a command output (a named check locks it; otherwise it is a session observation), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The first reading of the file is in [01](01-first-contact.md); the period facts are in [`review/digs.md`](review/digs.md).

## 1. The wrapper: the entry point is not in `.text`

`SplitSecond.exe` has a `.secu` section and its entry point lies inside it **[obs]**. That is the signature of a SecuROM-wrapped executable: a section added to the finished PE file, whose code runs first. Two companion DLLs, `paul.dll` and `rld.dll`, carry the online-activation messages and read `lang.ini` to localise them **[obs]** (digs E12).

**[ctx?]** SecuROM was a commercial protection suite applied by the publisher's side to retail PC games of the late 2000s, often with an online activation step. **[inf]** The two weeks between the link date (5 May 2010) and the date of the final executable (19 May 2010) most likely correspond to this wrapper being applied ([01](01-first-contact.md) §5).

## 2. What was done: the file on disk is readable as it is

The entropy of `.text` on disk is about 6.4 to 6.6 bits per byte **[obs]**. That is the range of ordinary compiled x86 code, not of encrypted or compressed code. The consequence is the working method of the whole project: **the code can be analysed statically as it is** (`objdump`, then Ghidra, see [06](06-rea-and-ghidra.md)), without running the game.

The first proof that the static reading works: the loading strings (`%s.Static.ark` and the like) are found through the `push imm32` instructions that reference them **[obs]**. The loader built from them is the subject of [09](09-rtti-and-ark-classes.md) and [15](15-original-game-architecture.md) §2.

## 3. What was not done

Two things were deliberately left undone: removing the protection, and dumping the running process to recover decrypted code.

**[inf]** Neither was needed: since `.text` is not encrypted on disk (section 2), the file already gives access to the code that a dump would have been meant to recover.

## 4. An inconsistency in how the rule was applied

The rule was stated in two steps that do not agree.

1. The first statement was "SecuROM will not be removed".
2. A memory dump was then proposed as an alternative. That amounts to getting around the same protection by another route.
3. When the user later requested a dump, it was refused and the proposal withdrawn: analysing the file on disk is enough.

The user also said that SecuROM was "probably disabled". This cannot be verified from the file, and it does not change the method **[?]**. **[inf]** Read together, the two steps show the limit is on the outcome (do not defeat the protection), not on one technique: a different technique reaching the same outcome would breach it too.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is the executable protected? | yes: `.secu` section, entry point inside it, `paul.dll` and `rld.dll` | **[obs]** |
| Can the code be read without running it? | yes: entropy of `.text` about 6.4 to 6.6 | **[obs]** |
| Was the protection removed or the process dumped? | no, and a dump request was refused | decision |
| Was the rule applied consistently from the start? | no: a dump was first proposed, then withdrawn | recorded above |

**What is not known yet.** Whether SecuROM is "probably disabled" in the user's copy (not verifiable here); what `paul.dll` and `rld.dll` do beyond their activation messages; how the wrapper behaves at run time, which this note does not cover. Later the rule was relaxed to running the original and observing it from the outside (the **[run]** tag, [38](38-reference-captures.md)); dumping, patching and injection stay excluded without a new explicit go.
