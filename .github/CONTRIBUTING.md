# Contributing to `wit`

Thank you for considering contributing to **`wit`**! Whether you're fixing a bug, optimizing memory usage, building a new File Comparator Plugin, or sharing an Automation/AI workflow blueprint, you are warmly welcome here.

## Core Principles

1. **Minimal Resource Footprint**: Always keep RAM and CPU budgets top of mind (backend idle `< 30 MB`, 60fps UI scrolling on massive repositories).
2. **100% Free & Commercial-Friendly Licenses**: Every Rust crate and npm dependency must use a permissive license (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, CC0, MPL-2.0). Never introduce GPL/AGPL/SSPL or commercial-restricted dependencies — `deny.toml` enforces this.
3. **Zero Shell Injection**: External commands and Git invocations must always use explicit `argv` arrays, never interpolated shell strings.

## Development Setup

### Prerequisites
- **Rust** (stable, edition 2024)
- **Node.js** 20+ & **npm**
- **Git** 2.38+

### Running Locally
```bash
# 1. Install frontend dependencies
cd web && npm install && cd ..

# 2. Run Rust backend API + WebSocket server (port 4747)
cargo run --bin wit -- --port 4747 --repo .

# 3. In another terminal, start Svelte 5 Vite dev server (port 5173, proxies /api)
cd web && npm run dev
```

### Running Tests & Checks
```bash
# Rust tests & lints
cargo test --workspace
cargo clippy --workspace --all-targets

# Frontend typecheck & production bundle
cd web && npm run check && npm run build
```

## Building a Custom File Comparator Plugin

You can contribute a new comparator plugin under `plugins/<your-plugin-id>/` with a `wit-plugin.json` manifest:
- **`kind: "web"`**: Sandboxed HTML/JS listening for `wit:compare` via `window.postMessage` (see `plugins/markdown-visual-diff/`).
- **`kind: "wasm"`**: Any language compiled to WebAssembly exporting `memory`, `wit_alloc`, and `wit_compare` (runs in `wasmi` with CPU fuel limits).
- **`kind: "cli"`**: Adapter wrapping any external diff tool using `{{left}}`, `{{right}}`, `{{path}}` placeholders.

## Pull Request Process

1. Fork the repository and create a feature branch (`git checkout -b feat/amazing-feature`).
2. Add or update unit/integration tests covering your changes.
3. Ensure `cargo test --workspace` and `cd web && npm run check && npm run build` pass cleanly.
4. Open a Pull Request describing the motivation, behavior, and any resource/performance impact.
