---
name: cynn
description: >-
  Inspect codebase archaeology and provenance to find the true introducing commit (genesis),
  associated Pull Request/Merge Request discussions, and author rationale with 95%+ token savings
  compared to raw git log or blame. Use when asked why code exists, who introduced a change,
  what PR introduced a function, or to audit a module for dormant legacy code.
---

# Codebase Archaeology with `cynn`

Use this skill to determine **why** code was written and **which PR/issue** introduced it, without burning thousands of tokens on raw `git log -p`, full `git blame`, or recursive diffs.

---

## Why Use `cynn` Instead of Raw Git Commands

| Approach | Typical Token Cost | Failure Mode |
| :--- | :--- | :--- |
| `git log -S "..." -p` | 5,000 – 30,000+ tokens | Pollutes context with linter/rebase diffs; loses PR context |
| `git blame <file>` | 3,000 – 15,000+ tokens | Attributes lines to formatting, squashes, or mass renames |
| **`cynn <target> --json`** | **~150 – 250 tokens** | **Traces past noise to true genesis & links the actual PR** |

---

## Quick Reference

### 1. Investigating a Specific Line or Range
Use `--json` for structured, compact output:
```bash
# Specific line
cynn src/core/auth.rs:42 --json

# Multi-line range or function block
cynn src/core/auth.rs:40-60 --json

# Method / symbol target
cynn src/core/auth.rs:verify_token --json
```

### 2. Investigating Remote Code (Zero-Clone)
Inspect repositories without cloning them locally:
```bash
cynn https://github.com/owner/repo/blob/main/src/service.rs#L42 --json
```

### 3. Auditing a Folder for Dormant Legacy & Risk Hotspots
Instead of reading all files in a folder, get a high-density risk breakdown:
```bash
cynn audit src/module/ --json
```
Flags:
- `--min-dormant-months <N>`: Threshold to flag untouched legacy code (default: 24 months).

---

## Interpreting JSON Output

`cynn <target> --json` returns a compact schema:

```json
{
  "target": "src/core/auth.rs:42",
  "genesis_commit": {
    "sha": "494d161bb1...",
    "short_sha": "494d161",
    "author_name": "Alice Dev",
    "author_date": "2 years ago",
    "subject": "feat(auth): add token revocation"
  },
  "confidence": "high",
  "intent_summary": "Add token revocation list to prevent replay attacks during session logout (#3343)",
  "pr_reference": "#3343",
  "pr_details": {
    "number": 3343,
    "title": "feat(auth): add token revocation",
    "url": "https://github.com/owner/repo/pull/3343"
  },
  "is_multi_origin": false,
  "origins": [...]
}
```

### Key Fields for Reasoning
* **`pr_reference` & `pr_details`**: The exact GitHub/GitLab PR or Bitbucket MR where code was reviewed and merged.
* **`intent_summary`**: High-signal summary of *why* the author introduced the change.
* **`confidence`**: 
  - `high`: Verified against pull request description, discussions, or issue tickets.
  - `medium`: Verified via merge commit or substantive multi-paragraph commit rationale.
  - `low`: Heuristically derived from single-line commit subject.
* **`is_multi_origin`**: If `true`, different lines in the requested range originated from different commits. Inspect `origins` for slice breakdowns.

---

## Best Practices
1. **Always pass `--json`**: Avoids ANSI color escape codes and returns raw structured JSON optimized for agent parsing.
2. **Scope the range**: Prefer line ranges (`:10-25`) or functions over entire files to get pin-point genesis attribution.
3. **Handle air-gapped / offline repos**: `cynn` automatically extracts commit trailers (`#123`, `!123`, `See merge request !...`) without requiring network tokens.
