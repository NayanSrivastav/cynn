# Changelog

All notable changes to `cynn` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Planned
- **v0.3.0**: Jira REST API (`JIRA_BASE_URL` + `JIRA_API_TOKEN`) and Linear API (`LINEAR_API_KEY`) connectors.
- **v0.3.0**: Tree-sitter AST & symbol-aware tracking for methods, classes, and syntax blocks.

---

## [0.2.7] - 2026-11-29

### Fixed & Optimized
- **Full Local Packfile Cache (20x-30x Archaeology Speedup)**: Replaced blobless partial clone caching (`--filter=blob:none`) with standard full Git cloning. In deep archaeology with `git blame -w -C -C -M`, blobless clones forced thousands of on-demand lazy blob fetch child processes over HTTPS, consuming hundreds of seconds of CPU time and triggering lock contention. Full packfile caching downloads compressed deltas in a single stream, delivering 20s-35s audits matching local clone speeds.
- **Automatic Blobless Cache Upgrade**: Automatically detects legacy partial/promisor clones created by prior versions in `~/.cache/cynn/remotes/` (`is_partial_or_promisor_repo`) and seamlessly upgrades them to full local packfile clones.
- **Eliminated Duplicate "Cloning into..." Output**: Streamlined clone execution to eliminate retry fallback loops that produced duplicate progress messages on nonexistent or invalid repositories.
- **Tree URL & Out-of-CWD Audit Path Resolution**: Resolved git discovery and symlink prefix stripping issues (`/var` vs `/private/var` on macOS) when auditing local absolute paths or remote tree subpaths, preventing false `scanned_files: 0` drops.
- **Expanded Source Language File Extensions**: Added native extension support in `cynn audit` for Groovy (`.groovy`, `.gvy`, `.gy`, `.gsh`), Dart (`.dart`), Kotlin script (`.kts`), C/C++ headers/sources (`.cc`, `.cxx`, `.hh`, `.hxx`), Objective-C (`.m`, `.mm`), Lua (`.lua`), Zig (`.zig`), Elixir/Erlang (`.ex`, `.exs`, `.erl`, `.hrl`), Clojure (`.clj`), F# (`.fs`), OCaml (`.ml`), Haskell (`.hs`), SQL (`.sql`), R (`.r`), Perl (`.pl`), Protobuf (`.proto`), GraphQL (`.graphql`), Solidity (`.sol`), Vue (`.vue`), Svelte (`.svelte`), and JSON (`.json`).
- **Deep Hierarchy Traversal**: Increased maximum directory traversal depth from 8 to 32 levels and raised default candidate file ceiling to 2,000 files, preventing premature truncation on deeply nested enterprise packages.
- **Explicit Audit Failure Diagnostics**: If all discovered source files fail git analysis, `run_audit` now returns an explicit descriptive error instead of silently returning `scanned_files: 0`.

---

## [0.2.6] - 2026-11-29

### Added
- **Remote-Only Repository Archaeology**: Direct analysis and codebase audits on remote Git repositories without requiring prior manual cloning. Supports direct web URLs (e.g. `cynn https://github.com/apache/groovy/blob/master/src/main/java/ASTNode.java#L42`), `-C / --repo <url>`, and `cynn audit <url>`. Automatically provisions high-speed, blobless caches (`--filter=blob:none`) in `~/.cache/cynn/remotes/` with deterministic hashing.
- **Interactive Runtime Authentication Setup Wizard**: Helpful, guided setup wizard in the terminal when unauthenticated `gh`/`glab` CLI or missing tokens are detected. Explains the detected platform, presents exact login commands (`gh auth login`, `glab auth login`), offers session token entry, or 1-key Enter press fallback to 100% offline Git trailer mode. Guarantees non-blocking, instant offline fallback for MCP, CI, pipes, and `--json`.

---

## [0.2.5] - 2026-11-29

### Added
- **Codebase Archaeology Audit (`cynn audit`)**: Recursively audits files and directories for dormant legacy code, unrecorded rationale, high-churn multi-origin compositions, and unverified DAGs. Classifies risks into deterministic tiers (`Critical`, `High`, `Medium`, `Low`) with deterministic sorting (risk tier descending, file path ascending).
- **Model Context Protocol (MCP) stdio Adapter (`cynn --mcp`)**: Native JSON-RPC stdio server compliant with the Model Context Protocol for Claude Code, Cursor, GitHub Copilot, and Cline. Exposes `cynn_lineage` and `cynn_audit` tools with structured parameters.
- **Ignore Revisions Integration**: Full support for `--ignore-rev <sha>`, `--ignore-revs-file <file>`, automatic detection of `.git-blame-ignore-revs`, and Git config `blame.ignoreRevsFile`. Includes automatic short-SHA expansion and graceful skipping of unknown/rebased commits.
- **Universal Offline Trailer Resolution**: Sub-millisecond trailer resolution for GitLab (`See merge request !123`), Bitbucket (`Merged in ... (pull request #123)`), GitHub squash merges (`(#123)`), and air-gapped repositories with zero network dependencies.
- **Persistent Disk Caching**: Fast disk-backed cache at `.git/cynn/enrich_cache.json` eliminating redundant network lookups across runs.

### Fixed
- **Audit Intent Truncation**: Capped audit item `intent` at $\le 200$ characters with single-line whitespace normalization in `cynn audit` and MCP `cynn_audit`, while keeping full multi-paragraph descriptions in `cynn_lineage`.
- **Multi-Origin Ancestry Optimization**: Pre-sorts candidate origin SHAs chronologically and skips redundant `git merge-base --is-ancestor` child process spawns, accelerating multi-origin audits by up to 5x.
- **GitLab MR Sigil Normalization**: Standardized GitLab MR references to `!` sigil (e.g. `!1075`) across both CLI and JSON output schemas.
- **Multi-Origin Function Provenance**: When querying multi-origin methods and ranges, reports the introducing commit and MR reference of the oldest origin rather than dropping PR citations.

---

## [0.2.4] - 2026-11-24

### Fixed
- **Terminal Header Box Rendering**: Fixed incomplete, open-ended, and asymmetrical ANSI header box borders in terminal output. The header box now dynamically computes exact display widths, fully encloses code snippets and accordions with matching corners (`╭`, `╮`, `╰`, `╯`) and vertical pipes (`│ ... │`), expands tabs cleanly, accurately measures display widths for Unicode symbols, and safely truncates abnormally long lines to prevent border blowout.
- **Documentation & README Box Alignment**: Symmetrically aligned code preview boxes in `README.md` and `docs/index.html` to a consistent 85 columns.

---

## [0.2.3] - 2026-11-24

### Changed
- **Rebranded to `cynn`**: Full project rebrand to `cynn` (Old English `/kɪn/` — lineage, kin, descent, ancestral origin) with dual binary invocation (`cynn` and `git cynn`), reserved on crates.io.

### Fixed
- **Platform-Linked MR Association**: Prevent false disqualifications when a commit carries no Jira ticket key (e.g., "temp" or WIP commits) but the platform-linked Merge Request provides the ticket key. The MR is now accurately associated.
- **Bundle & Hotfix MR Handling**: Platform-linked MRs with mismatched ticket keys (e.g. commit COLL-7391 inside bundle MR !622 titled COLL-7357) are no longer rejected with `pr_details: None`. They are accepted as associated bundle MRs with review discussions preserved and an explicit audit warning recorded.
- **Cross-File Copy Attribution**: Added `-C -C -M` copy and rename detection flags to `trace_line_evolution` and prevented line history walkback from overwriting cross-file copy-detected genesis commits discovered by deep blame.
- **Network Latency & Milestone Fallback**: Eliminated redundant sequential HTTP network requests by adding in-memory session caching for remote commit PR lookups and bounding milestone fallback queries to at most 3 commits.

---

## [0.2.2] - 2026-11-23

### Added
- **Rejected PR Audit Trail**: Explicitly records and outputs candidate Pull Requests / Merge Requests disqualified due to Jira/issue key conflicts (e.g. GitLab MR `!1097` COLL-7406 rejected against commit COLL-7431) across ANSI, Markdown, and JSON.
- **Function-Level Targeting**: Support targeting functions by name using `path/to/file.ext:function_name` or `-L :func:file` syntax.
- **Unified Diff Patch Inspection**: Added `-p` / `--diff` flag to output the unified patch from the introducing genesis commit.
- **Dual Blame Attribution**: Each origin slice now records both its authoritative genesis commit and its latest HEAD blame commit (`blame_commits` and `blame_sha`) for side-by-side comparison.

### Fixed
- **Multi-Origin Line Attribution Bug**: Fixed an issue where naive coordinate tracing via `git log -L` walked backward past line insertion boundaries into ancient predecessor commits (e.g., falsely attributing lines 1810–1816 of `MessageSyncDelegateImpl.java` to `4730eb6db`). Line origins are now accurately dissected via whitespace- and copy-invariant blame (`-w -C -C -M`).
- **Multi-Origin Genesis Semantics**: Multi-origin ranges explicitly assign `genesis_commit: null`, attribute distinct introducing commits per slice, and prune milestones older than the earliest introducing commit of the block.
- **Historical Milestones Preservation**: Fixed timeline shadowing in single-origin blocks to preserve all intermediate evolution revisions and assign exactly one genesis marker.
- **Issue Key Delimiter Parsing**: Expanded token parsing delimiters to include `/`, `:`, `(`, `)`, `[`, `]`, `,` to accurately isolate issue keys from branch names like `feature/COLL-7431`.
- **Confidence Scoring Enforcement**: Enforced strict confidence evaluation ensuring subject-only branch-name commits evaluate to `Low` confidence.

---

## [0.2.1] - 2026-11-23

### Added
- Automated GitHub Actions multi-platform binary release pipeline for macOS (Apple Silicon `aarch64` and Intel `x86_64`) and Linux (`x86_64`).
- Universal one-line installer script (`install.sh`) with automated SHA-256 checksum verification and architecture detection.
- Homebrew formula (`Formula/cynn.rb`) for native package management.

---

## [0.2.0] - 2026-11-22

### Added
- Multi-platform remote context resolution supporting GitHub (`gh` CLI / REST API), GitLab (`glab` CLI / REST API), and Bitbucket.
- Pull request discussion and reviewer comment classification (`is_technical`).
- Companion test correlation engine discovering related test files (`*.test.*`, `*_spec.*`) without duplicate or self-matching entries.
- Machine-readable `--json` schema output designed for autonomous coding agents (Claude Code, Cursor, Cline).
- Documentation portal and landing page at `https://nayansrivastav.github.io/cynn/`.

---

## [0.1.0] - 2026-11-22

### Added
- Initial release: local-first provenance engine replacing `git blame` blind alleys.
- Deterministic Git DAG traversal isolating true introducing genesis commits across renames (`-M`, `--follow`) and whitespace churn (`-w`).
- Terminal ANSI dossier box rendering and GitHub-flavored Markdown export (`--md`).
