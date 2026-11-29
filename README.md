# cynn

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/cynn-logo.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/cynn-logo-light.svg">
  <img alt="cynn logo" src="assets/cynn-logo.svg" width="380">
</picture>

<h3>The Codebase Archaeology CLI and Agent Forensic Primitive</h3>

<p>
  <strong>Don't just blame it, trace its cynn.</strong>
</p>

[![Crates.io](https://img.shields.io/crates/v/cynn.svg)](https://crates.io/crates/cynn)
[![CI](https://github.com/NayanSrivastav/cynn/actions/workflows/ci.yml/badge.svg)](https://github.com/NayanSrivastav/cynn/actions)
[![Rust](https://img.shields.io/badge/rust-1.78%2B-orange.svg)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

[Quickstart](#quickstart) •
[Audit Command](#codebase-audit) •
[Why AI Agents Need cynn](#why-ai-agents-need-historical-provenance) •
[Why Not `git blame`?](#why-not-git-blame) •
[Features](#features) •
[Agent & MCP Integration](#agent-integration--mcp-protocol) •
[Contributing](#contributing)

</div>

---

## The Core Problem

### For Human Developers: The Dead-End `git blame`
It is 4:00 PM on a Tuesday. You are reviewing unfamiliar legacy code in your payments service:

```typescript
// src/billing/stripe_webhook.ts
if (event.id.startsWith("evt_test_") && payload.attempt > 1) {
  return 200; // Why is this check here? Is it safe to delete?
}
```

You run standard `git blame`:
```text
a3f89b1 Bob 2024-02-10 "refactor: run prettier across billing"
```

**Dead end.** Bob left the company two years ago, and the commit was an automated formatting pass that touched 800 files.

To find the truth, you must now:
1. Run `git log -S "evt_test_" -p` to hunt through raw diffs.
2. Step through merge commits and file renames.
3. Search GitHub for the original Pull Request.
4. Read closed issues and reviewer comments to understand the edge case.

**Result: 40 minutes of cognitive drain for a 3-line check.**

---

### For AI Coding Agents: The Silent Regression Trap
Autonomous AI coding agents (**Claude Code**, **Cursor**, **Devin**, **Codex**) are increasingly tasked with refactoring, modernizing, and optimizing codebases.

However, **code without history is an incomplete prompt**:
* An agent only sees the *static syntax* of the current file at `HEAD`.
* When an agent sees an obscure defensive condition, retry loop, or rate limiter, it lacks the historical rationale.
* The agent considers it "redundant" or "unidiomatic", refactors it away, and **silently reintroduces a production bug** that was resolved two years ago after a grueling postmortem.
* Standard unit tests often fail to catch these edge cases because the regression only manifests under rare production constraints.

> **The Pre-Refactoring Safety Invariant:**  
> Before modifying or deleting legacy code, an agent must query `cynn` to uncover the historical constraints, linked issues, and reviewer decisions that brought that code into existence.

---

## The Solution: `cynn` (or `git cynn`)

Run `cynn` directly on the file and line:

```bash
cynn src/billing/stripe_webhook.ts:88
# or
git cynn src/billing/stripe_webhook.ts:88
```

Within **sub-second time**, `cynn` traverses parent commits, tracks code across moves and renames, correlates the true commit with GitHub PR discussions, and outputs an archaeological dossier:

```text
╭─ Lineage: src/billing/stripe_webhook.ts:88 ───────────────────────────────────────╮
│ › if (event.id.startsWith("evt_test_") && payload.attempt > 1) { return 200; }   │
╰───────────────────────────────────────────────────────────────────────────────────╯

📌 Genesis (Introducing Commit)
   Commit:    e819b2c (2022-04-12, 2 years ago)
   Author:    Sarah Chen <sarah@acme.dev>
   PR:        #412: "Handle duplicate sandbox webhook retries from Stripe API v2"
   Intent:    "Stripe test-mode webhooks retry up to 5x even on 200 in sandbox when
               fixtures take >2s. This prevents infinite retry storms in CI."

📜 Evolution Timeline
   ● 2023-08-19  904ab12  (#904)
     refactor: migrate webhook handlers to billing service
   ★ 2022-04-12  e819b2c  (#412)
     feat: handle duplicate sandbox webhook retries from Stripe API v2

🧪 Evidence & Confidence
   Related Tests: tests/billing/stripe_webhook.test.ts
   PR URL:        https://github.com/acme/payment/pull/412
   Linked Issues: #398
   Review Note:   alex: "Make sure this check only triggers on attempt > 1 so first attempt errors alert."
   Confidence:    High (Explicit PR / reviewer rationale verified)
```

---

## The Archaeological Matrix: `git log -L` vs. `git blame + gh/glab` vs. `cynn`

Developers frequently ask: *"How does `cynn` compare to `git log -L` and standard `git blame`?"*

The short answer:
* **`git log -L` answers: "How did this code mutate over time?"**  
  Built into Git and operates strictly offline. Shows the line-by-line before/after diff for every change touching a range or function.
* **`cynn` answers: "Why does this code exist, and what was the intent?"**  
  Crosses the Git boundary into remote code review platforms. Follows past reformatting noise to the introducing genesis commit, surfaces PR/MR descriptions, reviewer rationale, and linked Jira tickets, and produces deterministic, token-efficient JSON for AI agents.

| Capability | `git log -L` (Built-in Git) | `git blame` + `glab`/`gh` script | `cynn` |
| :--- | :---: | :---: | :---: |
| **Primary Question** | "How did code change?" | "Who touched this line?" | **"Why does this code exist?"** |
| **Data Scope** | Local commits only | Local commit + naive remote API | **Local DAG + PRs, Reviews, Tickets & Discussions** |
| **Bypasses formatting / lint noise** | Manual inspection | ❌ Stops at formatting commits | **✅ Automatic (`-w` DAG traversal to genesis)** |
| **PR / MR Correlation** | ❌ None (Git doesn't store PRs) | ❌ Often attaches wrong PR (e.g. omnibus merges) | **✅ Validated ticket & branch key correlation** |
| **Substantive Reviewer Rationale** | ❌ None | ❌ Unstructured comments & "+1" noise | **✅ Surfaces verified architectural decisions** |
| **Multi-Origin Block Dissection** | ❌ Raw diff hunks | ❌ Blames entire block to single SHA | **✅ Dissects contiguous lines into distinct origins** |
| **Unified Diff Inspection** | ✅ Built-in patch per commit | ❌ Requires manual `git show` | **✅ Optional `--diff` (`-p`) flag directly in output** |
| **Function-level targeting** | ✅ `-L :func:file` | ❌ Line numbers only | **✅ `file:func`, `file::func`, or `-L :func:file`** |
| **AI Agent Consumption** | ❌ 1,000–5,000+ tokens of raw diffs | ❌ Unstructured & unverified | **✅ <500 tokens structured JSON with confidence tiers** |
| **Zero-Hallucination Fallback** | ✅ Built-in | ❌ Fails without remote API | **✅ Universal Git commit trailers (`See merge request !123`)** |

---

## Quickstart

### Installation

#### macOS (Homebrew)
```bash
brew tap nayansrivastav/tap
brew install cynn
```

#### Linux & macOS (Universal Script)
```bash
curl -fsSL https://raw.githubusercontent.com/NayanSrivastav/cynn/main/install.sh | sh
```

#### From Crates.io (Cargo)
```bash
cargo install cynn
```
*(Installs both `cynn` and `git-cynn` commands into your Cargo bin directory).*

### Authentication & Remote Enrichment

`cynn` enriches historical commits with PR/MR titles, descriptions, inline review comments, and linked issues. It supports both **Direct HTTPS REST APIs** (zero CLI binaries required) and **local CLI sessions**:

| Platform | Environment Variable | CLI Fallback |
| :--- | :--- | :--- |
| **GitHub** | `export GITHUB_TOKEN="<pat>"` or `GH_TOKEN` | `gh auth login` |
| **GitLab** | `export GITLAB_TOKEN="<pat>"` or `GL_TOKEN` | `glab auth login` |
| **Bitbucket** | `export BITBUCKET_TOKEN="<app-password>"` | Offline commit trailers |

* **Zero-Config CLI Detection:** If you are already logged in via `gh` or `glab`, `cynn` automatically detects your credentials and config files (`glab-cli/config.yml`) with zero manual setup.
* **Offline & Air-gapped Fallback:** If no token or CLI is configured, `cynn` seamlessly falls back to universal Git commit trailers (`See merge request !123`, `Merged in ... (pull request #42)`) with zero network dependencies.

### Basic Commands

#### Line & Function Lineage
```bash
# Trace a specific line
cynn src/billing/stripe_webhook.ts:88

# Or invoke as a native Git subcommand
git cynn src/billing/stripe_webhook.ts:88

# Trace a block of lines
cynn src/billing/stripe_webhook.ts:80-120

# Trace a named function or method across file shifts
cynn src/billing/stripe_webhook.ts:handleWebhook

# Include the introducing unified diff patch directly
cynn src/billing/stripe_webhook.ts:88 --diff

# Skip mass reformatting or bot commits during blame traversal
cynn src/billing/stripe_webhook.ts:88 --ignore-rev <sha> --ignore-revs-file .git-blame-ignore-revs

# Export clean Markdown or machine-readable JSON for agents
cynn src/billing/stripe_webhook.ts:88 --md
cynn src/billing/stripe_webhook.ts:88 --json

# Analyze remote repository directly via GitHub/GitLab web URL (auto-cloned into cache)
cynn https://github.com/apache/groovy/blob/master/src/main/java/org/codehaus/groovy/ast/ASTNode.java#L42

# Analyze remote repository with -C / --repo
cynn --repo https://github.com/apache/groovy src/main/java/org/codehaus/groovy/ast/ASTNode.java:42
```

#### Codebase Archaeology Audit
Audit entire folders or modules for dormant legacy code, missing rationale, and risk hot spots:
```bash
# Audit a local module or directory
cynn audit application/src/main/java

# Audit a remote repository directly
cynn audit https://github.com/apache/groovy

# Set custom dormancy threshold (default: 24 months) and output structured JSON
cynn audit . --min-dormant-months 12 --json

# Run audit while ignoring formatting revisions
cynn audit src/ --ignore-rev <sha> --ignore-revs-file .git-blame-ignore-revs
```

#### Model Context Protocol (MCP) Server
Launch `cynn` as a native MCP stdio server for autonomous coding agents (Claude Code, Cursor, Copilot, Cline):
```bash
cynn --mcp
```

---

## Features

### 1. True Genesis Detection & DAG Traversal
Standard `git blame` stops at the most recent commit touching a line. `cynn` traverses parent commits backward through the Git revision DAG, ignoring whitespace deltas (`-w`), mass code formatting commits, and file moves (`-C`, `-M`) until it isolates the **true introducing commit**.

### 2. Multi-Origin Block Dissection
When querying a multi-line range, different lines frequently originate from different commits. Rather than falsely attributing the entire block to line 1's commit, `cynn` dissects the block into contiguous slices and reports the genesis commit for each slice:
```text
🧩 Multi-Origin Range (2 distinct introducing commits):
   Lines 80-85: 5b2004f by Sarah Chen (2 years ago) — "introduce sandbox guard"
   Lines 86-90: 904ab12 by Marcus Vance (1 year ago) — "add exponential backoff"
```

### 3. Remote-Only Repository Archaeology
Analyze repositories you haven't cloned locally. Pass a GitHub/GitLab blob URL (`https://github.com/owner/repo/blob/main/file.rs#L42`), a remote repo with `--repo <url>`, or audit a remote repo with `cynn audit <url>`. `cynn` automatically provisions a high-speed, fully packed local cache in `~/.cache/cynn/remotes/` and executes archaeology seamlessly at local memory-mapped speeds.

### 4. Interactive Runtime Authentication Setup Wizard
When neither CLI credentials (`gh`, `glab`) nor environment variables are found in an interactive terminal, `cynn` presents a helpful setup wizard:
* Explaining which platform and repository was detected.
* Displaying exact commands to authenticate (`gh auth login`, `glab auth login`).
* Prompting for an optional Personal Access Token (PAT) for the current session.
* Allowing a 1-key Enter press to proceed 100% offline using local Git commit trailers.
* **Non-Interactive Guarantee:** Non-interactive environments (MCP stdio, CI pipelines, redirected pipes, `--json`) automatically and silently fall back to offline trailers without blocking.

### 5. Multi-Platform Remote Support (GitHub, GitLab, Bitbucket & Generic Git)
Code commits record *what* changed; code review platforms record *why*. `cynn` inspects your repository's remote origin and enriches the historical dossier using the appropriate platform provider:
* **GitHub (`github.com`)**: Discovers merged, closed, and active PRs associated with historical commits via `gh pr list --state all` or REST API. Surfaces PR descriptions, conversation comments, inline code review thread comments, and linked issues.
* **GitLab (`gitlab.com` & Self-Hosted)**: Mines GitLab Merge Requests via `glab mr list` or REST API and resolves standard GitLab commit trailers (`See merge request !123`).
* **Bitbucket (`bitbucket.org` & Data Center)**: Resolves Bitbucket Pull Requests and approvals via native merge commit trailers (`Merged in branch (pull request #123)`).
* **Generic / Air-Gapped Git**: Operates 100% offline without network calls or API credentials by parsing universal commit trailers (`#123`, `!123`, `PR-123`).

### 6. Zero-Hallucination Confidence Engine
For AI agents and human auditors, distinguishing hard verified historical evidence from heuristic inference is critical. `cynn` deterministically classifies confidence into a four-tier verification hierarchy:

| Tier | Deterministic Criteria | Typical Evidence |
| :--- | :--- | :--- |
| **`High`** | Substantive PR / MR description (>20 chars) or verified technical reviewer decision. | Pull request description, inline review discussion, or reviewer approval note. |
| **`Medium`** | Substantive Git commit description (>20 chars) or verified multi-origin composition. | Multi-line commit body or distinct multi-origin slice boundaries (all slices DAG-verified). |
| **`Low`** | PR / MR title, single-line commit subject only, or unverified DAG fallback. | Single-line commit summary or merge message without extended rationale, or fallback to HEAD blame. |
| **`None`** | Zero rationale recorded in history. | Bare commits without explanations. **`cynn` never hallucinates or invents reasons.** |

> 💡 **Heuristic Noise Filtering:** Technical reviewer comment classification uses a heuristic noise-reduction filter (minimum length & generic phrase suppression like LGTM, +1, thanks) to surface actionable engineering rationale rather than formal semantic verification.

📖 *Learn more in the [Evidence & Confidence Documentation](https://nayansrivastav.github.io/cynn/#confidence-tiers).*

---

## Agent Integration & MCP Protocol

`cynn` is built from the ground up as an **Agent Forensic Primitive**. It can be consumed by AI coding agents either as a persistent **Model Context Protocol (MCP)** stdio server or via direct CLI JSON execution (`--json`).

### 1. Connecting via Model Context Protocol (MCP)

`cynn` exposes a high-performance JSON-RPC stdio server compliant with the standard [Model Context Protocol (MCP)](https://modelcontextprotocol.io/).

#### Client Configuration

##### Claude Code CLI
Add `cynn` directly with a single command:
```bash
claude mcp add cynn -- cynn --mcp
```
Or create a project-level `.mcp.json`:
```json
{
  "mcpServers": {
    "cynn": {
      "command": "cynn",
      "args": ["--mcp"]
    }
  }
}
```

##### Claude Desktop
Add to `~/Library/Application Support/Claude/claude_desktop_config.json` (macOS) or `%APPDATA%\Claude\claude_desktop_config.json` (Windows):
```json
{
  "mcpServers": {
    "cynn": {
      "command": "cynn",
      "args": ["--mcp"]
    }
  }
}
```

##### Cursor
Add to your project's `.cursor/mcp.json` or through **Cursor Settings > Features > MCP > Add New MCP Server**:
```json
{
  "mcpServers": {
    "cynn": {
      "command": "cynn",
      "args": ["--mcp"]
    }
  }
}
```

##### VS Code & GitHub Copilot Chat
Add to `.vscode/settings.json`:
```json
{
  "github.copilot.chat.mcpServers": {
    "cynn": {
      "command": "cynn",
      "args": ["--mcp"]
    }
  }
}
```

##### Cline / Roo Code
Add to `cline_mcp_settings.json`:
```json
{
  "mcpServers": {
    "cynn": {
      "command": "cynn",
      "args": ["--mcp"]
    }
  }
}
```

---

#### Registered MCP Tools

| Tool | Purpose | Parameters |
| :--- | :--- | :--- |
| **`cynn_lineage`** | Reconstruct true genesis commit, PR discussions, reviewer decisions, and confidence for any line range or method. | `target` (string, required): e.g. `'src/main.rs:1-10'`, `'billing.ts:processRefund'`, or `'calc.rs:42'`<br>`repo` (string, optional): Repository path (defaults to current directory)<br>`diff` (bool, optional): Include introducing unified diff patch<br>`ignore_revs` (string[], optional): List of commit SHAs to ignore<br>`ignore_revs_file` (string, optional): Path to file listing commits to ignore |
| **`cynn_audit`** | Audit a file or directory for dormant legacy code, unrecorded rationale, and risk hot spots. | `path` (string, optional, default: `'.'`): Path to audit<br>`repo` (string, optional): Repository path<br>`min_dormant_months` (int, optional, default: `24`): Dormancy threshold<br>`ignore_revs` (string[], optional): Commit SHAs to ignore<br>`ignore_revs_file` (string, optional): Path to ignore-revs file |

---

### 2. Antigravity & Agent Skill (`.agents/skills/cynn/SKILL.md`)

`cynn` provides a pre-packaged skill for agentic IDEs (Antigravity, Cursor, Claude Code) located at `.agents/skills/cynn/SKILL.md` (or `skills/cynn/SKILL.md`).

#### Why Use the Skill?
- **95%+ Token Reduction**: Instead of burning 5,000–30,000+ tokens running raw `git log -p` or full `git blame` across whole files, the skill guides the agent to query pin-point ranges with `cynn <target> --json` returning compact ~150–250 token payloads.
- **Zero-Clone Remote Queries**: Instructs agents to query web URLs directly (`cynn https://github.com/...#L42 --json`) without cloning the repository.
- **Progressive Disclosure**: Keeps system prompts lightweight; the agent only activates the skill instructions when code provenance or legacy audit questions arise.

To install the skill in your project:
```bash
mkdir -p .agents/skills/cynn
curl -sL https://raw.githubusercontent.com/NayanSrivastav/cynn/main/skills/cynn/SKILL.md -o .agents/skills/cynn/SKILL.md
```

---

### 3. Real-World Agent Interaction Examples

#### Example 1: The Pre-Refactoring Safety Check
> **Human Prompt to Agent:**  
> *"Before refactoring the `cleanup` method in `MessageSyncHistoryCleanupService.java`, use cynn to check why it was originally introduced and if any reviewer constraints exist."*

**Agent Tool Call:**
```json
{
  "name": "cynn_lineage",
  "arguments": {
    "target": "application/src/main/java/.../MessageSyncHistoryCleanupService.java:cleanup"
  }
}
```
**Agent Finding:**  
The agent discovers commit `0613452` (MR `!1075`, Jira `COLL-7221`) introduced the method to resolve deadlocks during high-volume sync flushes. The agent preserves the defensive lock without introducing a regression.

#### Example 2: Module Health & Risk Audit
> **Human Prompt to Agent:**  
> *"Audit the `application/src/main/java` module with cynn. Report files flagged as High or Critical risk and explain why."*

**Agent Tool Call:**
```json
{
  "name": "cynn_audit",
  "arguments": {
    "path": "application/src/main/java",
    "min_dormant_months": 24
  }
}
```
**Agent Finding:**  
The agent receives a deterministic, sorted report identifying files untouched for 59 months with zero recorded commit rationale, prioritizing refactoring candidates safely.

#### Example 3: Bypassing Formatter Commits
> **Human Prompt to Agent:**  
> *"Trace lines 20-30 in `calc.rs`, ignoring the reformatting commit `31ed145`."*

**Agent Tool Call:**
```json
{
  "name": "cynn_lineage",
  "arguments": {
    "target": "calc.rs:20-30",
    "ignore_revs": ["31ed145"]
  }
}
```

---

### 3. Direct CLI JSON Execution & Schemas

AI coding agents can also invoke `cynn` directly with `--json` to retrieve structured provenance:

```bash
cynn src/billing/stripe_webhook.ts:88 --json
```

### Structured Output Schema

```json
{
  "file_path": "src/billing/stripe_webhook.ts",
  "line_range": "88",
  "code_snippet": "if (event.id.startsWith(\"evt_test_\") && payload.attempt > 1) { return 200; }",
  "is_multi_origin": false,
  "genesis_commit": {
    "sha": "e819b2c8d23fa89b21a81234901f4c78129034aa",
    "short_sha": "e819b2c",
    "author_name": "Sarah Chen",
    "author_email": "sarah@acme.dev",
    "author_date": "2022-04-12 14:22:10",
    "subject": "feat: handle duplicate sandbox webhook retries from Stripe API v2",
    "body": "Stripe test-mode webhooks retry up to 5x even on 200 in sandbox when fixtures take >2s."
  },
  "origins": [
    {
      "line_start": 88,
      "line_end": 88,
      "genesis_sha": "e819b2c8d23fa89b21a81234901f4c78129034aa",
      "short_sha": "e819b2c",
      "author": "Sarah Chen",
      "date": "2022-04-12 14:22:10",
      "summary": "feat: handle duplicate sandbox webhook retries from Stripe API v2",
      "history_resolved": true,
      "fallback_used": false
    }
  ],
  "pr_reference": "#412",
  "pr_details": {
    "number": 412,
    "title": "Handle duplicate sandbox webhook retries from Stripe API v2",
    "url": "https://github.com/acme/payment/pull/412",
    "body_summary": "Stripe test-mode webhooks retry up to 5x even on 200 in sandbox when fixtures take >2s.",
    "reviewer_highlights": [
      "alex: \"Make sure this check only triggers on attempt > 1 so first attempt errors alert.\""
    ],
    "linked_issues": ["#398"]
  },
  "intent_summary": "Handle duplicate sandbox webhook retries from Stripe API v2: Stripe test-mode webhooks retry up to 5x...",
  "confidence": "High",
  "confidence_docs": "https://nayansrivastav.github.io/cynn/#confidence-tiers",
  "fallback_used": false,
  "enrichment_status": "enriched",
  "related_tests": ["tests/billing/stripe_webhook.test.ts"],
  "evolution": [
    {
      "date": "2023-08-19 11:05:22",
      "commit_sha": "904ab12...",
      "short_sha": "904ab12",
      "author": "Marcus Vance",
      "summary": "refactor: migrate webhook handlers to billing service",
      "pr_reference": "#904",
      "is_genesis": false
    },
    {
      "date": "2022-04-12 14:22:10",
      "commit_sha": "e819b2c...",
      "short_sha": "e819b2c",
      "author": "Sarah Chen",
      "summary": "feat: handle duplicate sandbox webhook retries from Stripe API v2",
      "pr_reference": "#412",
      "is_genesis": true
    }
  ]
```

#### Audit Output Schema (`cynn audit <dir> --json`)

```json
{
  "target_path": "application/src/main/java",
  "scanned_files": 104,
  "min_dormant_months": 24,
  "critical_count": 0,
  "high_risk_count": 10,
  "medium_risk_count": 94,
  "low_risk_count": 0,
  "dormant_count": 10,
  "unrecorded_intent_count": 0,
  "items": [
    {
      "file_path": "application/src/main/java/LegacyService.java",
      "total_lines": 340,
      "primary_sha": "e819b2c",
      "author": "Sarah Chen",
      "date": "2021-03-15",
      "confidence": "high",
      "intent": "feat: introduce distributed state sync across message brokers with deduplication guardrails…",
      "is_multi_origin": true,
      "origin_slices_count": 4,
      "is_dormant": true,
      "age_months": 44,
      "risk_tier": "high",
      "risk_reasons": [
        "Untouched for 44 months",
        "High churn composition across 4 origin slices"
      ]
    }
  ]
}
```

---

## Privacy & Security

* **100% Local Git Processing:** All DAG traversal and blame analysis happens locally on your machine.
* **Local CLI Authentication:** Remote GitHub queries use your local authenticated `gh` session. No tokens are sent to third-party servers.
* **Zero Telemetry:** No tracking, analytics, or background network calls.

---

## Contributing

We welcome contributions from engineers who care about developer tooling and software forensics!
Please read our [Contributing Guide](CONTRIBUTING.md) and [Development Guidelines](DEVELOPMENT.md) before submitting pull requests.

---

## License

This project is licensed under the [MIT License](LICENSE).
