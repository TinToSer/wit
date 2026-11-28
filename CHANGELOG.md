# Changelog

All notable changes to **wit** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-11-28

### Added
- **Multi-Repo Tab Bar**: Open, switch, and close multiple repositories side-by-side with persisted tab state (`localStorage`).
- **Compare Any Two Refs & `.patch` Export (`CompareView`)**: Diff any branch, tag, or commit SHA against any other ref with ahead/behind commit counts, changed-file comparator host, and 1-click `.patch` download (`/api/git/compare`, `/api/git/patch`).
- **Repository Insights & Pulse Analytics (`InsightsView`)**: Pure SVG 52-week contribution heatmap, top contributors leaderboard, weekday & 24-hour commit rhythm charts, language breakdown bar, and file churn hotspots with direct File History links (`/api/git/insights`).
- **File History Time-Travel (`FileHistoryModal`)**: Inspect full `git log --follow` evolution of any file across renames and compare against parent commit or `HEAD` using any registered Comparator Plugin (`/api/git/file-history`).
- **Zero-Dependency Syntax Highlighting (`highlight.ts`)**: Instant dual-theme (Obsidian Dark & Pearl Light) syntax highlighting in Unified Diffs, Split Diffs, and Blame views with a live toggle.
- **1-Click AI / Smart Local Commit Message Drafting**: Draft conventional commit messages from staged changes offline (zero-latency local synthesizer) or via Ollama, OpenAI-compatible, Gemini, or Anthropic (`/api/automation/ai/commit-message`).
- **Power-User Navigation & Slide-Up Safe Git Console (`Ctrl+\``)**: Right-click commit context menu (checkout, branch, tag, compare vs HEAD, cherry-pick, revert, reset soft/mixed/hard, rebase, export `.patch`, copy SHA/subject), Vim-style `j`/`k` and arrow commit navigation, custom `InputActionModal` replacing native browser prompts, and a non-shell `argv` Git Console drawer with live command log stream (`/api/git/exec`).

### Security
- **Localhost-Only CORS**: Restricted API CORS origins strictly to `127.0.0.1` and `localhost`.
- **Repository Path-Traversal Guards**: Added `safe_repo_join` across `read_blob`, `discard_files`, and `resolve_conflict` to block `..` or absolute paths escaping the repository root.

## [0.1.0] - 2026-11-27

### Added
- **Rust + Svelte 5 Single-Binary Architecture**: `wit` compiles into a single ~16 MB static binary idling at ~25 MB RAM with live backend RAM/CPU telemetry in the status bar.
- **Hybrid Git Engine (`wit-core`)**: Combines `gitoxide` (`gix`) for low-latency in-process reads, `imara-diff` for Histogram + word-level diffs, and `git` CLI for complete porcelain parity.
- **Smart Clone Modal Toggle**: Animated **Only Tree Info** (`--filter=blob:none`, plus optional treeless `--filter=tree:0`) vs **Full Data** toggle switch with streaming WebSocket progress.
- **Full Git Workbench**: High-DPI virtualized `<canvas>` Commit Graph, file/hunk/line-level staging, 3-way merge conflict resolver, visual interactive rebase, branches, tags, stashes, worktrees, submodules, reflog time-travel, tree & blame explorer, bisect wizard, and code/commit search.
- **File Comparator Plugin System (`wit-plugins`)**:
  - Built-in Text/Code Diff, Visual Image Diff (Swipe Slider / Side-by-Side / Onion Skin), Semantic JSON/YAML/TOML Diff, CSV/TSV Table Diff, and Binary Hex Comparator.
  - 3 extensible custom plugin tiers: Sandboxed Web UI (`wit-comparator-sdk`), fuel-bounded pure-Rust WASM (`wasmi`), and external CLI/JSON-RPC comparators.
  - Reference custom Web comparator plugin (`plugins/markdown-visual-diff`) and in-app plugin creator.
- **Automation Mode, Macros & AI Agent Studio (`wit-automation`)**:
  - Background daemon with auto-fetch remote commit detection, debounced FS watcher (`notify`), and scheduled jobs.
  - Composable `Trigger -> Conditions -> Actions` engine supporting branch globs, file globs, commit/author regex, and diff content regex.
  - Safe `argv` external program runner with `{{placeholder}}` expansion (zero shell injection), AI agent runner (Ollama, OpenAI-compatible, Anthropic, Gemini, CLI agents) with inline commit review annotations, SMTP email, webhooks, Git actions, and Dry-Run simulator.
- **100% Free Commercial-Friendly Licensing**: Strict permissive license allowlist enforced in `deny.toml` (MIT / Apache-2.0 / BSD / ISC / Zlib).
