use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    /// Built-in native UI/Rust comparator
    Builtin,
    /// Sandboxed HTML/JS ES module comparator loaded via iframe + wit-comparator-sdk
    Web,
    /// Pure-Rust sandboxed WebAssembly comparator executed via `wasmi` with fuel/RAM bounds
    Wasm,
    /// External CLI / JSON-RPC comparator executable (e.g., difftastic, custom Python/Go/Rust tool)
    Cli,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginMatchers {
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub globs: Vec<String>,
    #[serde(default)]
    pub mime_prefixes: Vec<String>,
    #[serde(default)]
    pub magic_hex: Vec<String>,
    #[serde(default)]
    pub match_all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub kind: PluginKind,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_priority")]
    pub priority: i32,
    #[serde(default = "default_modes")]
    pub modes: Vec<String>,
    #[serde(default)]
    pub matchers: PluginMatchers,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub builtin: bool,
}

fn default_priority() -> i32 {
    50
}

fn default_modes() -> Vec<String> {
    vec!["2-way".into()]
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchedPlugin {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    pub priority: i32,
    pub score: i32,
    pub reason: String,
    pub modes: Vec<String>,
    pub web_entry_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareRequest {
    pub plugin_id: String,
    pub file_path: String,
    pub left_label: String,
    pub right_label: String,
    pub left_bytes: Vec<u8>,
    pub right_bytes: Vec<u8>,
    pub base_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum ComparatorOutput {
    /// Structured semantic tree diff (e.g., JSON/YAML/TOML/AST key-value changes)
    SemanticTree {
        summary: String,
        entries: Vec<SemanticDiffEntry>,
    },
    /// Binary hex diff table
    Hex {
        left_size: usize,
        right_size: usize,
        diff_byte_count: usize,
        rows: Vec<HexDiffRow>,
        truncated: bool,
    },
    /// Tabular diff (CSV / TSV)
    Table {
        headers: Vec<String>,
        rows: Vec<TableDiffRow>,
    },
    /// Sandboxed HTML fragment produced by a WASM or CLI plugin
    Html {
        summary: String,
        html: String,
    },
    /// Structured text/JSON output from external plugin
    StructuredJson {
        summary: String,
        data: serde_json::Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticDiffEntry {
    pub path: String,
    pub kind: String, // "added" | "removed" | "modified" | "type_changed"
    pub left_value: Option<serde_json::Value>,
    pub right_value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexDiffRow {
    pub offset: usize,
    pub left_hex: Vec<Option<u8>>,
    pub right_hex: Vec<Option<u8>>,
    pub changed_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableDiffRow {
    pub row_index: usize,
    pub kind: String, // "unchanged" | "added" | "removed" | "modified"
    pub left_cells: Vec<String>,
    pub right_cells: Vec<String>,
    pub changed_cols: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePluginRequest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: PluginKind,
    pub extensions: Vec<String>,
    pub globs: Vec<String>,
    pub priority: Option<i32>,
    /// For `web`: HTML/JS source; for `cli`: executable path
    pub entry_content_or_cmd: String,
    #[serde(default)]
    pub args: Vec<String>,
}
