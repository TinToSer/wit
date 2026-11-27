# Changelog

All notable changes to **wit** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
