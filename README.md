<div align="center">

<img src="assets/logo.svg" alt="wit logo" width="88" height="88" />

# wit

### **The 25 MB Web Git Client — Native Rust Speed, Plugin File Comparators & AI Workflow Automation**

<p>
  <a href="https://tintoser.github.io/wit/"><img src="https://img.shields.io/badge/🌐_Live_Website-tintoser.github.io%2Fwit-38bdf8?style=for-the-badge" alt="Live Website" /></a>
  <a href="https://github.com/TinToSer/wit/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/TinToSer/wit/ci.yml?style=for-the-badge&label=CI&color=34d399" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT_(100%25_Commercial_Free)-a78bfa?style=for-the-badge" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Idle_RAM-~25_MB-10b981?style=for-the-badge" alt="25 MB RAM" />
  <img src="https://img.shields.io/badge/Single_Binary-~16_MB-f59e0b?style=for-the-badge" alt="16 MB Binary" />
</p>

<p>
  <a href="https://github.com/TinToSer/wit/stargazers"><img src="https://img.shields.io/github/stars/TinToSer/wit?style=social" alt="GitHub Stars" /></a>
  <a href="https://github.com/TinToSer/wit/network/members"><img src="https://img.shields.io/github/forks/TinToSer/wit?style=social" alt="GitHub Forks" /></a>
  <a href="https://github.com/TinToSer/wit/discussions"><img src="https://img.shields.io/github/discussions/TinToSer/wit" alt="Discussions" /></a>
</p>

<p>
  <b><a href="https://tintoser.github.io/wit/">Interactive Website & Live Demos</a></b> &nbsp;·&nbsp;
  <b><a href="#-quick-start-30-seconds">Quick Start</a></b> &nbsp;·&nbsp;
  <b><a href="#-comparator-plugin-system">Comparator Plugins</a></b> &nbsp;·&nbsp;
  <b><a href="#-automation-mode--ai-agents">Automation & AI</a></b> &nbsp;·&nbsp;
  <b><a href=".github/CONTRIBUTING.md">Contribute</a></b>
</p>

<br />

<a href="https://tintoser.github.io/wit/">
  <img src="assets/hero-banner.png" alt="wit — Ultra-Fast Web Git Client" width="100%" />
</a>

</div>

---

> **Tired of Electron Git clients eating 800 MB of RAM just to render a commit graph?**
> **`wit`** is a blazing-fast, single-binary Web Git client engineered from scratch in **Rust** (`axum` + `gitoxide` + `imara-diff` + `wasmi` + SQLite) and **Svelte 5** (70 KB gzipped). It idles at **~25 MB RAM**, ships **every Git capability**, lets you plug in custom comparators for **any file type**, and turns Git into an **autonomous macro & AI agent engine**.

---

## ⚡ Why Developers Switch to `wit`

| Capability | **`wit`** | Typical Electron Git GUIs | Terminal TUIs |
| :--- | :---: | :---: | :---: |
| **Idle Memory Footprint** | **~25 MB RAM** | 450 – 950 MB RAM | ~15 – 40 MB RAM |
| **Distribution Size** | **~16 MB single static binary** | 180 – 350 MB installer | ~10 – 25 MB |
| **UI Speed & Visual Polish** | **60/120fps Canvas Graph + Svelte 5** | Heavy Chromium DOM | Text-only |
| **Clone Toggle: Tree-Only vs Full Data** | **✅ Built-in toggle (`blob:none` / `tree:0`)** | ❌ Rarely exposed | Manual CLI flags |
| **Extensible File Comparator Plugins** | **✅ Web (`iframe`) + WASM (`wasmi`) + CLI** | ❌ Closed / Paid | ❌ Text diff only |
| **Background Auto-Fetch + Pattern Automation** | **✅ Native daemon + safe `{{placeholders}}`** | ❌ No | ❌ No |
| **Trigger AI Agents (Ollama / OpenAI / Gemini / Claude / CLI)** | **✅ Built-in + inline commit annotations** | Paid add-ons only | External scripts |
| **Commercial License** | **✅ 100% Free MIT (enforced via `deny.toml`)** | Paid per seat | Mostly MIT/GPL |

---

## ✨ Core Features

### 1. 🌳 Smart Clone Popup — **Only Tree Info** ↔ **Full Data** Toggle
Clone massive monorepos in **seconds** instead of waiting for gigabytes of historical blobs:
- **Only Tree Info** (`--filter=blob:none`, plus optional ultra-light treeless `--filter=tree:0`): Downloads the complete commit graph and directory tree structure immediately with near-zero disk/RAM payload. File blobs download transparently on-demand when opened or diffed.
- **Full Data**: Complete offline clone with live WebSocket streaming progress (enumerating, counting, compressing, receiving, resolving deltas).

### 2. 🧬 Complete Git Workbench — Zero Compromises
- **Multi-Repo Tab Bar & High-DPI Canvas Commit Graph**: Switch between repositories in persisted tabs; scroll 100k+ commits smoothly with colored Bezier lanes, right-click commit context menus, `j`/`k` keyboard navigation, ref pills, inline AI badges, and instant search by message, author, branch, path, or diff regex (`-G`).
- **Precision Staging + 1-Click AI / Smart Commit Drafting**: Stage, unstage, or discard entire files, individual hunks, or **specific selected lines** with `imara-diff` Histogram + word-level highlights + zero-dependency syntax highlighting. Draft conventional commit messages in one click locally offline or via Ollama/OpenAI/Gemini/Claude.
- **Compare Any Two Refs + `.patch` Export & File History Time-Travel**: Diff any branch, tag, or SHA against any other ref with ahead/behind logs and 1-click `.patch` export; open `git log --follow` File History Time-Travel from any diff, blame, or churn hotspot.
- **Repository Insights & Pulse Analytics**: 52-week contribution heatmap, contributor leaderboard, weekday/24h commit rhythm, language breakdown, and file churn hotspots — rendered in pure zero-dependency SVG.
- **3-Way Merge Conflict Resolver & Slide-Up Safe Git Console (`Ctrl+\``)**: Visual `Base` / `Ours` / `Theirs` conflict resolution, visual **Interactive Rebase**, **Reflog Time-Travel**, **Tree & Blame Explorer** (syntax highlighted!), **Worktrees**, **Submodules**, **Stashes**, **Tags**, **Git Bisect Wizard**, **`Ctrl+K` Command Palette**, and a zero-shell-injection **Safe Git Console** drawer.

### 3. 🧩 Multi-Tier File Comparator Plugin System
Never stare at *"Binary files differ"* again. `wit` automatically ranks and picks the best comparator by **magic bytes**, **glob**, **extension**, or **MIME type** — and lets you switch comparators on the fly:

- **Shipped Built-in Comparators**:
  - **Text & Code Diff** (Unified & Split, Histogram algorithm, word-level highlights)
  - **Visual Image Diff** (Interactive **Swipe Slider**, **Side-by-Side**, and **Onion Skin** blend)
  - **Semantic JSON / YAML / TOML Diff** (Ignores key-order & formatting noise)
  - **CSV / TSV Table Comparator** (Cell-level spreadsheet diff)
  - **Binary Hex Comparator** (Synchronized byte-level hex view)
- **3 Open Plugin Tiers**:
  - **Web UI Plugins (`kind: "web"`)**: Sandboxed HTML/JS talking over `wit-comparator-sdk` (`postMessage`) — see [`plugins/markdown-visual-diff`](plugins/markdown-visual-diff).
  - **WASM Plugins (`kind: "wasm"`)**: Compile Rust, Go, C, or AssemblyScript to `.wasm`; runs in pure-Rust **`wasmi`** with strict CPU fuel budgets.
  - **CLI / JSON-RPC Plugins (`kind: "cli"`)**: Wrap `difftastic`, `exiftool`, Python, or any custom tool with `{{left}}` / `{{right}}` / `{{path}}`.

<details>
<summary><b>🛠 Build a Custom Web Comparator Plugin in 15 Lines</b></summary>

Drop a folder into `plugins/my-diff/` (or create it directly inside `wit`'s **Plugins** tab!):

```json
// plugins/my-diff/wit-plugin.json
{
  "id": "community.my-diff",
  "name": "My Custom Comparator",
  "version": "1.0.0",
  "kind": "web",
  "entry": "index.html",
  "priority": 95,
  "matchers": { "extensions": ["svg", "xml"] }
}
```

```html
<!-- plugins/my-diff/index.html -->
<script>
  window.addEventListener('message', ({ data }) => {
    if (data?.type !== 'wit:compare') return;
    // data.filePath, data.leftText, data.rightText, data.leftUrl, data.rightUrl
    document.body.innerHTML = `<pre>${data.filePath}: ${data.leftText.length}B -> ${data.rightText.length}B</pre>`;
  });
  window.parent.postMessage({ type: 'wit:plugin-ready' }, '*');
</script>
```
</details>

### 4. 🤖 Automation Mode, Macros & AI Agent Triggers
Flip on **Automation Mode** and let `wit` work in the background while you code:
- **Triggers**: `Remote Auto-Fetch` (detects exact `old_sha..new_sha` commits on remote branches *before* you pull!), `Local Commit`, `Branch Change`, `Working Tree File Change` (`notify`), `Periodic Schedule`, or `1-Click Manual Macro`.
- **Smart Matchers**: Combine branch globs (`main`, `release/*`), file path globs (`migrations/*.sql`, `src/auth/**`), commit message/author regex, and **Diff Content Regex** (`(?i)(DROP TABLE|API_KEY|unsafe|TODO)`).
- **Composable Actions**:
  - **External Program Runner**: Safe explicit `argv` execution (zero shell injection!) with live placeholder expansion: `{{repo.path}}`, `{{branch}}`, `{{commit.sha}}`, `{{commit.short_sha}}`, `{{commit.author}}`, `{{commit.subject}}`, `{{files.changed}}`, `{{diff.temp_file}}`, `{{match.lines}}`.
  - **AI Agent Runner**: Connect **Local Ollama**, **OpenAI-compatible APIs**, **Anthropic Claude**, **Google Gemini**, or **Local CLI Agents** (`claude`, `gemini`, `codex`, custom scripts). Reviews are stored in SQLite and pinned as **live AI badges right on the commit graph**.
  - **SMTP Email**, **HTTP Webhooks** (Slack / Discord / Teams / CI), **In-App Notifications**, and **Git Commands**.
- **Dry-Run Simulator**: Test any workflow rule against any commit SHA before enabling it.

---

## 🏗 Architecture

```mermaid
flowchart LR
    UI["Svelte 5 Web UI (70 KB gz)<br/>Canvas Graph · Clone Toggle · Plugin Host"] <-->|"HTTP + WebSocket"| Server["wit Single Binary (~16 MB · ~25 MB RAM)<br/>Rust + Axum + SQLite WAL"]
    Server --> Git["wit-core<br/>gitoxide (gix) + imara-diff + git CLI"]
    Server --> Plug["wit-plugins<br/>Web iframe · wasmi WASM · CLI"]
    Server --> Auto["wit-automation<br/>Auto-Fetch · FS Watcher · Safe Argv · AI Bridge"]
    Auto --> AI["Ollama / OpenAI / Gemini / Claude / CLI Agents"]
    Auto --> Ext["External Programs · SMTP · Webhooks"]
```

---

## 🚀 Quick Start (30 Seconds)

### Option 1 — Build Single Binary from Source
**Prerequisites**: [Rust (stable)](https://rustup.rs/), [Node.js 20+](https://nodejs.org/), and [Git](https://git-scm.com/).

```bash
# 1. Clone wit
git clone https://github.com/TinToSer/wit.git
cd wit

# 2. Build the Svelte 5 Web UI (gets embedded directly into the Rust binary)
cd web && npm install && npm run build && cd ..

# 3. Compile the optimized single binary & run it
cargo build --release
./target/release/wit --port 4747 --repo .
```

Open **[http://127.0.0.1:4747](http://127.0.0.1:4747)** — press **`Ctrl+K`** anytime for the Command Palette!

### Option 2 — CLI Flags
```bash
wit --host 127.0.0.1 --port 4747 --repo /path/to/repo --automation
```

### Option 3 — Development Mode (Hot Reload)
```bash
# Terminal 1: Rust API + WebSocket backend
cargo run --bin wit -- --port 4747 --repo .

# Terminal 2: Svelte 5 Vite dev server
cd web && npm run dev
```

---

## 🗺 Roadmap

- [x] Hybrid `gitoxide` + `git` CLI engine & `imara-diff` word-level diffing
- [x] Clone popup with animated **Only Tree Info** (`--filter=blob:none` / `tree:0`) ↔ **Full Data** toggle
- [x] High-DPI virtualized Canvas Commit Graph + 3-Way Conflict Resolver + Visual Interactive Rebase
- [x] Multi-tier Comparator Plugin System (Built-in + Sandboxed Web + `wasmi` WASM + CLI)
- [x] Automation Mode daemon, Diff-Regex matching, safe `{{placeholder}}` program triggers & AI Agent bridge
- [x] Multi-Repo Tab Bar, Compare Any Two Refs + `.patch` export, File History Time-Travel, Insights & Pulse Heatmap, Zero-Dep Syntax Highlighting, 1-Click AI Commit Drafting, & Safe Git Console (`Ctrl+\``)
- [ ] Built-in PDF, Jupyter Notebook (`.ipynb`), and AST structural comparator plugins
- [ ] GitHub / GitLab / Gitea PR inline comment sync
- [ ] Native desktop wrapper option (WebView) & Homebrew / Winget / Cargo packages

---

## 🤝 Contributing & License

Contributions, custom comparator plugins, and workflow blueprints are hugely welcome! Read [CONTRIBUTING.md](.github/CONTRIBUTING.md) and [SECURITY.md](.github/SECURITY.md) to get started.

- **License**: Released under the **[MIT License](LICENSE)** — 100% free for personal, open-source, and commercial use. Dependency licenses are strictly audited via [deny.toml](deny.toml).

<div align="center">
  <br />
  <a href="https://star-history.com/#TinToSer/wit&Date">
    <img src="https://api.star-history.com/svg?repos=TinToSer/wit&type=Date&theme=dark" alt="Star History Chart" width="680" />
  </a>
  <br /><br />
  <b>If <code>wit</code> saves your RAM and supercharges your Git workflow, give it a ⭐ on GitHub!</b>
</div>
