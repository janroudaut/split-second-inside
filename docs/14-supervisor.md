# 14 — The supervisor: how does the work continue when nobody is prompting it?

**The request.** "Add a supervisor agent so that work continues alone, without regular prompting, and so that errors are recovered from without waiting for feedback". The constraints are those of the whole project: one machine shared with other work, a protected binary that must not be touched ([05](05-securom-and-limits.md)), no remote to push to, and an agent whose context is lost whenever a session ends. **What is the smallest mechanism that keeps a long reverse-engineering effort moving, and what can it not do?**

> Provenance: written by Claude under human direction. Tags: **[obs]** observed, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The mechanism is described by `SUPERVISOR.md`, `tools/supervisor/` and `specs/checks/check_git_safety.py`; the notes the supervisor feeds are [20](20-specs-and-checks.md) and [21](21-decision-registry.md).

## 1. Two pieces, deliberately simple

1. **`SUPERVISOR.md`** (project root) is the source of truth. It holds the mission, the guardrails, the protocol for one pass, error handling, the stop condition, the **backlog** (T1…T10 at the time, T1…T22 now) with status, attempts and notes, and the supervisor's journal.
2. **A scheduled wake-up** (a session cron, every ~30 min) whose prompt says only: "read `SUPERVISOR.md` and run its protocol". All the logic lives in the file, not in the cron, so the behaviour changes by editing the file, without touching the schedule.

A script, `tools/supervisor/health.sh`, gives the state summary in one command (analysis files, Ghidra project, memory, backlog), so that decisions need no expensive calls.

## 2. Why not a "real" separate agent

An isolated sub-agent would lose the context (formats, addresses, past mistakes) and would need a new briefing on every pass. Here the state persists in readable files (backlog, `docs/`, memory), so any pass can pick up where the last one stopped, even after a restart of Claude Code.

```mermaid
flowchart TD
  C(["Scheduled wake-up ~30 min"]) --> H["health.sh: state"]
  H --> T{"Task doing?"}
  T -- yes --> W
  T -- no --> TD["first todo"] --> W
  W["Short slice<br/>q.py / TSV first, REA next"] --> R{Result?}
  R -- useful --> D["docs/ + memory"] --> U["backlog + journal"] --> S([End of pass])
  R -- error --> E["mistakes.md"] --> A{"≤ 2 attempts<br/>≤ 3 approaches?"}
  A -- yes --> W
  A -- no --> B["blocked + QUESTIONS.md<br/>next task"] --> U
```

**[inf]** The slice order in the diagram follows the cost order set in [10](10-analysis-export.md): the text tables and `tools/q.py` first, REA calls next.

## 3. Error recovery without waiting

The protocol logs everything systematically, then changes method (max 2 attempts per approach, 3 approaches). If that fails, the task gets status `blocked` and a question goes into `docs/QUESTIONS.md`; the pass then **moves on to the next task**. Tool fallbacks are documented: Python and the TSV tables, the saved Ghidra project without re-analysis, `objdump`.

## 4. Limits to know about

- The wake-up is **session-only**: it exists only as long as this Claude session runs, and it expires after 7 days. If Claude Code is closed, a new session must be started (it re-reads `SUPERVISOR.md`) and the wake-up recreated.
- It fires only when the session is **idle**, not during a request in progress.
- The guardrails are written into the file (SecuROM, no publishing, no modification of the game or of the Claude config, shared machine). The supervisor cannot loosen them on its own: it writes a question and carries on.

## 5. The safety net: a strictly local git repository

A git repository was requested as a "safety net". It is **strictly local**: no remote, no push (`SUPERVISOR.md`, guardrail 3).

| | Content |
|---|---|
| **Tracked** | 112 files, 8.7 MB in the first commit: `docs/`, `specs/`, `tools/`, the crates `ssark/`, `hkx/`, `ss/`, `SUPERVISOR.md`, `FORMATS.md` and the text exports of `analysis/` |
| **Ignored** (`.gitignore`) | `out/` (6.6 GB of data extracted from the game), `tools/dds_out/` (textures), the Rust `target/` directories (nearly 3 GB), the Ghidra project (regenerable in ≈ 8 min), the Python caches and `.claude/` |

The tracked set is the text that took thinking to produce; the ignored set is what a command regenerates **[inf]**.

- **`tools/supervisor/snapshot.sh "<message>"`** runs `git add -A` and **refuses** to commit a file larger than 5 MB: that is a sign game data was about to be committed, so it unstages and exits with an error. Otherwise it makes a local commit with the attribution lines. It is run at the end of a pass.
- **`specs/checks/check_git_safety.py`** locks these guarantees in: repository not empty, no remote, no tracked file larger than 5 MB, nothing tracked under `out/`, `tools/dds_out/` or the Ghidra project.
- **A nested repository got in the way.** An empty repository created by `cargo new` inside `ssark/` blocked tracking of that folder. It was **moved** (not deleted) to `analysis/ssark-nested-git.bak/`; it contained no commits.
- **Limit.** This repository protects against a slip inside the project, **not** against losing the disk: there is no copy off the machine, on purpose. The game data and Claude's memory (`~/.claude/projects/…/memory`) are not in it.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How does work continue unprompted? | a ~30 min session cron that reads `SUPERVISOR.md` and runs its protocol | design |
| Where does the state live? | readable files: backlog, `docs/`, memory | design |
| What happens when a task keeps failing? | 2 attempts per approach, 3 approaches, then `blocked` and a question in `docs/QUESTIONS.md` | design |
| Can the wake-up outlive the session? | no: session-only, 7-day expiry, idle-only | **[obs]** |
| What stops game data from entering git? | `snapshot.sh` refuses files over 5 MB; `check_git_safety.py` verifies | design |

**What is not known yet.** Whether a persistent scheduler outside the session would be acceptable under the guardrails; how much a pass loses when the session is closed between two wake-ups; whether the 5 MB threshold of `snapshot.sh` can miss game data split into smaller files.
