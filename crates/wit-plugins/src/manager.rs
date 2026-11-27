use crate::cli_runner::run_cli_comparator;
use crate::matcher::match_plugins_for_file;
use crate::models::*;
use crate::semantic::{compare_csv_table, compare_hex, compare_structured};
use crate::wasm_runner::run_wasm_comparator;
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub struct PluginManager {
    plugin_dirs: Vec<PathBuf>,
    plugins: RwLock<Vec<LoadedPlugin>>,
}

impl PluginManager {
    pub fn new(plugin_dirs: Vec<PathBuf>) -> Self {
        let mgr = Self {
            plugin_dirs,
            plugins: RwLock::new(Vec::new()),
        };
        mgr.reload();
        mgr
    }

    pub fn reload(&self) {
        let mut all = builtin_plugins();

        for dir in &self.plugin_dirs {
            if !dir.exists() {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let manifest_path = p.join("wit-plugin.json");
                        if manifest_path.exists() {
                            if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
                                if let Ok(mut manifest) = serde_json::from_str::<PluginManifest>(&raw) {
                                    manifest.builtin = false;
                                    // Avoid duplicate IDs
                                    all.retain(|existing| existing.manifest.id != manifest.id);
                                    all.push(LoadedPlugin {
                                        manifest,
                                        root_dir: Some(p),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        all.sort_by(|a, b| {
            b.manifest
                .priority
                .cmp(&a.manifest.priority)
                .then_with(|| a.manifest.name.cmp(&b.manifest.name))
        });

        if let Ok(mut guard) = self.plugins.write() {
            *guard = all;
        }
    }

    pub fn list(&self) -> Vec<PluginManifest> {
        self.plugins
            .read()
            .map(|g| g.iter().map(|p| p.manifest.clone()).collect())
            .unwrap_or_default()
    }

    pub fn set_enabled(&self, plugin_id: &str, enabled: bool) -> Result<PluginManifest> {
        let mut guard = self.plugins.write().map_err(|_| anyhow::anyhow!("Lock poisoned"))?;
        let plugin = guard
            .iter_mut()
            .find(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| anyhow::anyhow!("Plugin not found: {}", plugin_id))?;
        plugin.manifest.enabled = enabled;

        // Persist enabled flag for disk-backed plugins
        if let Some(ref root) = plugin.root_dir {
            let manifest_path = root.join("wit-plugin.json");
            let _ = std::fs::write(&manifest_path, serde_json::to_string_pretty(&plugin.manifest)?);
        }
        Ok(plugin.manifest.clone())
    }

    pub fn match_for_file(
        &self,
        file_path: &str,
        mime_type: &str,
        magic_hex: &str,
    ) -> Vec<MatchedPlugin> {
        let guard = match self.plugins.read() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        match_plugins_for_file(&guard, file_path, mime_type, magic_hex)
    }

    pub fn resolve_asset_path(&self, plugin_id: &str, asset_rel: &str) -> Option<PathBuf> {
        // Prevent path traversal
        if asset_rel.contains("..") || Path::new(asset_rel).is_absolute() {
            return None;
        }
        let guard = self.plugins.read().ok()?;
        let plugin = guard.iter().find(|p| p.manifest.id == plugin_id)?;
        let root = plugin.root_dir.as_ref()?;
        let candidate = root.join(asset_rel);
        if candidate.exists() && candidate.is_file() {
            Some(candidate)
        } else {
            None
        }
    }

    pub async fn run_compare(&self, req: CompareRequest) -> Result<ComparatorOutput> {
        match req.plugin_id.as_str() {
            "builtin.json-semantic" => {
                compare_structured(&req.file_path, &req.left_bytes, &req.right_bytes)
            }
            "builtin.hex-diff" => Ok(compare_hex(&req.left_bytes, &req.right_bytes)),
            "builtin.csv-table" => Ok(compare_csv_table(
                &req.file_path,
                &req.left_bytes,
                &req.right_bytes,
            )),
            _ => {
                let plugin = {
                    let guard = self
                        .plugins
                        .read()
                        .map_err(|_| anyhow::anyhow!("Lock poisoned"))?;
                    guard
                        .iter()
                        .find(|p| p.manifest.id == req.plugin_id)
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!("Comparator plugin not found: {}", req.plugin_id))?
                };

                match plugin.manifest.kind {
                    PluginKind::Wasm => {
                        let root = plugin
                            .root_dir
                            .as_ref()
                            .ok_or_else(|| anyhow::anyhow!("Missing plugin root directory"))?;
                        let wasm_path = root.join(&plugin.manifest.entry);
                        tokio::task::spawn_blocking(move || run_wasm_comparator(&wasm_path, &req))
                            .await?
                    }
                    PluginKind::Cli => run_cli_comparator(&plugin, &req).await,
                    PluginKind::Web | PluginKind::Builtin => {
                        bail!("Plugin `{}` executes inside the Web UI host", plugin.manifest.id)
                    }
                }
            }
        }
    }

    /// Scaffolds and registers a brand-new custom comparator plugin on disk!
    pub fn create_custom_plugin(&self, req: CreatePluginRequest) -> Result<PluginManifest> {
        let safe_id: String = req
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect();
        if safe_id.is_empty() {
            bail!("Invalid plugin ID");
        }
        let target_base = self
            .plugin_dirs
            .first()
            .ok_or_else(|| anyhow::anyhow!("No writable plugins directory configured"))?;
        let plugin_dir = target_base.join(&safe_id);
        std::fs::create_dir_all(&plugin_dir)?;

        let entry = match req.kind {
            PluginKind::Web => {
                let html_path = plugin_dir.join("index.html");
                std::fs::write(&html_path, &req.entry_content_or_cmd)?;
                "index.html".to_string()
            }
            PluginKind::Cli => req.entry_content_or_cmd.clone(),
            PluginKind::Wasm => req.entry_content_or_cmd.clone(),
            PluginKind::Builtin => bail!("Cannot create builtin plugin"),
        };

        let manifest = PluginManifest {
            id: safe_id,
            name: req.name,
            version: "0.1.0".into(),
            description: req.description,
            author: "user".into(),
            kind: req.kind,
            entry,
            args: req.args,
            priority: req.priority.unwrap_or(95),
            modes: vec!["2-way".into()],
            matchers: PluginMatchers {
                extensions: req.extensions,
                globs: req.globs,
                mime_prefixes: Vec::new(),
                magic_hex: Vec::new(),
                match_all: false,
            },
            enabled: true,
            builtin: false,
        };

        std::fs::write(
            plugin_dir.join("wit-plugin.json"),
            serde_json::to_string_pretty(&manifest)?,
        )?;
        self.reload();
        Ok(manifest)
    }
}

fn builtin_plugins() -> Vec<LoadedPlugin> {
    vec![
        LoadedPlugin {
            manifest: PluginManifest {
                id: "builtin.text-diff".into(),
                name: "Text & Code Diff".into(),
                version: "1.0.0".into(),
                description: "High-speed imara-diff Histogram text comparator with word-level highlights & hunk/line staging".into(),
                author: "wit".into(),
                kind: PluginKind::Builtin,
                entry: "text".into(),
                args: Vec::new(),
                priority: 50,
                modes: vec!["2-way".into(), "3-way".into()],
                matchers: PluginMatchers {
                    match_all: true,
                    ..Default::default()
                },
                enabled: true,
                builtin: true,
            },
            root_dir: None,
        },
        LoadedPlugin {
            manifest: PluginManifest {
                id: "builtin.image-diff".into(),
                name: "Visual Image Comparator".into(),
                version: "1.0.0".into(),
                description: "Side-by-side, interactive swipe slider, onion-skin opacity blend, and pixel difference view for images".into(),
                author: "wit".into(),
                kind: PluginKind::Builtin,
                entry: "image".into(),
                args: Vec::new(),
                priority: 110,
                modes: vec!["2-way".into()],
                matchers: PluginMatchers {
                    extensions: vec![
                        "png".into(),
                        "jpg".into(),
                        "jpeg".into(),
                        "gif".into(),
                        "webp".into(),
                        "svg".into(),
                        "bmp".into(),
                        "ico".into(),
                        "avif".into(),
                    ],
                    mime_prefixes: vec!["image/".into()],
                    magic_hex: vec!["89504E47".into(), "FFD8FF".into(), "47494638".into()],
                    ..Default::default()
                },
                enabled: true,
                builtin: true,
            },
            root_dir: None,
        },
        LoadedPlugin {
            manifest: PluginManifest {
                id: "builtin.json-semantic".into(),
                name: "Semantic JSON / YAML / TOML Diff".into(),
                version: "1.0.0".into(),
                description: "Structure-aware key/value diff ignoring formatting & key ordering noise".into(),
                author: "wit".into(),
                kind: PluginKind::Builtin,
                entry: "semantic".into(),
                args: Vec::new(),
                priority: 90,
                modes: vec!["2-way".into()],
                matchers: PluginMatchers {
                    extensions: vec!["json".into(), "yaml".into(), "yml".into(), "toml".into()],
                    mime_prefixes: vec!["application/json".into()],
                    ..Default::default()
                },
                enabled: true,
                builtin: true,
            },
            root_dir: None,
        },
        LoadedPlugin {
            manifest: PluginManifest {
                id: "builtin.csv-table".into(),
                name: "CSV / TSV Table Comparator".into(),
                version: "1.0.0".into(),
                description: "Cell-level spreadsheet table diff highlighting added, removed, and modified cells".into(),
                author: "wit".into(),
                kind: PluginKind::Builtin,
                entry: "table".into(),
                args: Vec::new(),
                priority: 90,
                modes: vec!["2-way".into()],
                matchers: PluginMatchers {
                    extensions: vec!["csv".into(), "tsv".into()],
                    mime_prefixes: vec!["text/csv".into()],
                    ..Default::default()
                },
                enabled: true,
                builtin: true,
            },
            root_dir: None,
        },
        LoadedPlugin {
            manifest: PluginManifest {
                id: "builtin.hex-diff".into(),
                name: "Binary Hex Comparator".into(),
                version: "1.0.0".into(),
                description: "Byte-level synchronized hex dump comparator for binary files".into(),
                author: "wit".into(),
                kind: PluginKind::Builtin,
                entry: "hex".into(),
                args: Vec::new(),
                priority: 30,
                modes: vec!["2-way".into()],
                matchers: PluginMatchers {
                    extensions: vec![
                        "bin".into(),
                        "exe".into(),
                        "dll".into(),
                        "so".into(),
                        "wasm".into(),
                        "dat".into(),
                        "pdf".into(),
                        "zip".into(),
                    ],
                    match_all: true,
                    ..Default::default()
                },
                enabled: true,
                builtin: true,
            },
            root_dir: None,
        },
    ]
}
