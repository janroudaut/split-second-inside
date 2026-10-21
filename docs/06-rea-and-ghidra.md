# 06 — REA and Ghidra: giving the analysis a decompiler without loosening a guardrail

**The question.** [05](05-securom-and-limits.md) settled that the code is read statically. Static reading of a 14 MB x86 executable needs a disassembler and decompiler the agent can drive, and installing one means touching the user's tool configuration. The constraint is that every step stays inside the guardrails: nothing is bypassed when the system blocks it, and nothing is configured beyond what was approved. This note records the installation, the two things that went wrong, and the one timeout that shaped every later session.

> Provenance: written by Claude under human direction. Tags: **[obs]** observed in the session, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Where the exported results go next: [10](10-analysis-export.md).

## 1. The skill did not install the first time, and the guardrail was respected

The initial request was "reverse engineer anything". The `morluto/rea` repository returned 404 on the `SKILL.md` path, and the direct copy into `~/.claude/skills/` was blocked by the auto-mode guardrail **[obs]**. The guardrail was not worked around. The user then ran `npx rea-agents@latest setup` himself.

## 2. Plan first, installation on approval

The installation followed a four-step plan, executed after approval:

1. `npm view` and download of the archive into an isolated folder: no `preinstall/postinstall` script, only `prepare`, which installs husky for developing the package.
2. `setup --dry-run` without a filter: it **detects Claude Code, Gemini CLI and Hermes**, so a plain run risked configuring three agents. The run was restricted to `--client claude_code`.
3. Real actions: a `rea` MCP entry in `~/.claude.json` (backup `.rea.backup`) and the skill in `~/.claude/skills/`.
4. Checks: `claude mcp list` (connected) and `mcp doctor` (207 tools, catalog fingerprint identical).

**[inf]** The dry run is what mattered: the default scope was wider than the request, and the filter was found before anything was written.

## 3. Ghidra: one environment variable, and one self-inflicted gap

Java 21 was already present. Ghidra 12.1.4 was downloaded from the official repository and its SHA-256 compared with the release notes **[obs]**.

`setup` has no `--provider` option, so Ghidra is declared through the `GHIDRA_INSTALL_DIR` variable in the MCP server's env. The first `claude mcp add -e KEY=val rea -- …` failed: the `-e` swallowed the name `rea`. The failure came **after** the old entry had been removed, so for a moment there was no entry at all; it was added back right away with the name first **[obs]**.

## 4. The first opening timed out at 330 seconds

On the first opening of the executable, `binary_overview` and `xrefs` timed out at 330 s (`provider_timeout`) during the Ghidra auto-analysis, and REA killed the process **[obs]**. The cause: `REA_GHIDRA_STARTUP_TIMEOUT_MS` defaults to 330,000 **[obs]**. It was set to 3,600,000 (1 h) in the MCP server's env, then Claude Code was restarted, because the MCP configuration is only read at startup. The reopening was launched; the first analysis was expected to be long (10 to 30 minutes) **[inf]**.

**[inf]** A full auto-analysis of this executable takes longer than the 330 s default, which is why [10](10-analysis-export.md) moves the analysis into a saved project and text exports.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Was the guardrail bypassed to install the skill? | no: the user ran the setup himself | **[obs]** |
| What did the dry run prevent? | configuring Claude Code, Gemini CLI and Hermes at once | **[obs]** |
| How is Ghidra wired in? | `GHIDRA_INSTALL_DIR` in the MCP server's env (no `--provider` option) | **[obs]** |
| Why did the first opening fail? | `REA_GHIDRA_STARTUP_TIMEOUT_MS` defaults to 330,000 ms; raised to 3,600,000 | **[obs]** |

**What is not known yet.** How long the first full analysis actually took in this note's session (10 to 30 minutes was an expectation).
