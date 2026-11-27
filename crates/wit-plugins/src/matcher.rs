use crate::models::{LoadedPlugin, MatchedPlugin, PluginKind};
use globset::Glob;
use std::path::Path;

/// Evaluates all enabled comparator plugins against a file's path, MIME type, and leading magic bytes.
pub fn match_plugins_for_file(
    plugins: &[LoadedPlugin],
    file_path: &str,
    mime_type: &str,
    magic_hex: &str,
) -> Vec<MatchedPlugin> {
    let ext = Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let magic_upper = magic_hex.to_ascii_uppercase();

    let mut matched = Vec::new();

    for p in plugins {
        if !p.manifest.enabled {
            continue;
        }
        let m = &p.manifest.matchers;
        let mut score: Option<(i32, String)> = None;

        // 1. Magic bytes (highest specificity)
        for mag in &m.magic_hex {
            if !mag.is_empty() && magic_upper.starts_with(&mag.to_ascii_uppercase()) {
                score = Some((p.manifest.priority + 120, format!("magic bytes {}", mag)));
                break;
            }
        }

        // 2. Glob pattern
        if score.is_none() {
            for pattern in &m.globs {
                if let Ok(glob) = Glob::new(pattern) {
                    if glob.compile_matcher().is_match(file_path) {
                        score = Some((p.manifest.priority + 100, format!("glob {}", pattern)));
                        break;
                    }
                }
            }
        }

        // 3. Extension
        if score.is_none() && !ext.is_empty() {
            if m.extensions
                .iter()
                .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext))
            {
                score = Some((p.manifest.priority + 80, format!("extension .{}", ext)));
            }
        }

        // 4. MIME prefix
        if score.is_none() && !mime_type.is_empty() {
            for prefix in &m.mime_prefixes {
                if mime_type.starts_with(prefix) {
                    score = Some((p.manifest.priority + 60, format!("mime {}", prefix)));
                    break;
                }
            }
        }

        // 5. Fallback catch-all
        if score.is_none() && m.match_all {
            score = Some((p.manifest.priority, "universal fallback".into()));
        }

        if let Some((final_score, reason)) = score {
            let web_entry_url = if p.manifest.kind == PluginKind::Web {
                Some(format!(
                    "/api/plugins/{}/assets/{}",
                    p.manifest.id,
                    p.manifest.entry.trim_start_matches('/')
                ))
            } else {
                None
            };
            matched.push(MatchedPlugin {
                id: p.manifest.id.clone(),
                name: p.manifest.name.clone(),
                kind: p.manifest.kind,
                priority: p.manifest.priority,
                score: final_score,
                reason,
                modes: p.manifest.modes.clone(),
                web_entry_url,
            });
        }
    }

    matched.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    matched
}
