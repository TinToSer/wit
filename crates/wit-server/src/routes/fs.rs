use crate::state::{ApiError, ApiResult, AppState};
use axum::extract::Query;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/fs/list", get(list_dir))
        .route("/fs/mkdir", post(make_dir))
        .route("/fs/pick-native", post(pick_native))
}

#[derive(Deserialize)]
struct ListDirQuery {
    path: Option<String>,
    #[serde(default)]
    include_files: bool,
}

#[derive(Serialize)]
struct FsShortcut {
    name: String,
    path: String,
}

#[derive(Serialize)]
struct FsEntry {
    name: String,
    path: String,
    is_dir: bool,
    is_git_repo: bool,
    size: Option<u64>,
}

#[derive(Serialize)]
struct FsListResponse {
    current_path: String,
    parent_path: Option<String>,
    drives: Vec<String>,
    shortcuts: Vec<FsShortcut>,
    entries: Vec<FsEntry>,
}

async fn list_dir(Query(q): Query<ListDirQuery>) -> ApiResult<Json<FsListResponse>> {
    let requested = q
        .path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let target = tokio::task::spawn_blocking(move || -> Result<FsListResponse, String> {
        let mut dir = match requested {
            Some(p) if p.exists() && p.is_dir() => p,
            Some(p) if p.parent().is_some_and(|par| par.exists() && par.is_dir()) => {
                p.parent().unwrap().to_path_buf()
            }
            _ => dirs::home_dir()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from(".")),
        };

        if let Ok(canon) = std::fs::canonicalize(&dir) {
            dir = strip_verbatim(&canon);
        }

        let parent_path = dir.parent().map(|p| p.to_string_lossy().to_string());
        let read = std::fs::read_dir(&dir)
            .map_err(|e| format!("Cannot read directory `{}`: {}", dir.display(), e))?;

        let mut entries = Vec::new();
        for item in read.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().to_string();
            // Skip Windows system noise files
            if name.eq_ignore_ascii_case("pagefile.sys")
                || name.eq_ignore_ascii_case("hiberfil.sys")
                || name.eq_ignore_ascii_case("System Volume Information")
                || name.eq_ignore_ascii_case("$Recycle.Bin")
            {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let is_dir = meta.is_dir();
            if !is_dir && !q.include_files {
                continue;
            }
            let is_git_repo = is_dir && path.join(".git").exists();
            entries.push(FsEntry {
                name,
                path: path.to_string_lossy().to_string(),
                is_dir,
                is_git_repo,
                size: if is_dir { None } else { Some(meta.len()) },
            });
        }

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| b.is_git_repo.cmp(&a.is_git_repo))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let mut shortcuts = Vec::new();
        if let Some(h) = dirs::home_dir() {
            shortcuts.push(FsShortcut {
                name: "Home".into(),
                path: h.to_string_lossy().to_string(),
            });
        }
        if let Some(d) = dirs::desktop_dir() {
            if d.exists() {
                shortcuts.push(FsShortcut {
                    name: "Desktop".into(),
                    path: d.to_string_lossy().to_string(),
                });
            }
        }
        if let Some(doc) = dirs::document_dir() {
            if doc.exists() {
                shortcuts.push(FsShortcut {
                    name: "Documents".into(),
                    path: doc.to_string_lossy().to_string(),
                });
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            shortcuts.push(FsShortcut {
                name: "Workspace".into(),
                path: cwd.to_string_lossy().to_string(),
            });
        }

        let drives = list_system_drives();

        Ok(FsListResponse {
            current_path: dir.to_string_lossy().to_string(),
            parent_path,
            drives,
            shortcuts,
            entries,
        })
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(target))
}

#[derive(Deserialize)]
struct MkdirReq {
    parent: String,
    name: String,
}

async fn make_dir(Json(req): Json<MkdirReq>) -> ApiResult<Json<Value>> {
    let name = req.name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == ".." {
        return Err(ApiError::bad_request("Invalid folder name"));
    }
    let full = Path::new(req.parent.trim()).join(name);
    tokio::fs::create_dir_all(&full)
        .await
        .map_err(|e| ApiError::bad_request(format!("Failed to create folder: {}", e)))?;
    Ok(Json(json!({ "path": full.to_string_lossy().to_string() })))
}

#[derive(Deserialize)]
struct NativePickReq {
    #[serde(default = "default_dir")]
    mode: String, // "dir" | "file"
    initial_dir: Option<String>,
    title: Option<String>,
}

fn default_dir() -> String {
    "dir".into()
}

async fn pick_native(Json(req): Json<NativePickReq>) -> ApiResult<Json<Value>> {
    let mode = req.mode;
    let initial = req.initial_dir.unwrap_or_default();
    let title = req.title.unwrap_or_else(|| {
        if mode == "file" {
            "Select File".into()
        } else {
            "Select Folder".into()
        }
    });

    let picked = tokio::task::spawn_blocking(move || run_native_dialog(&mode, &initial, &title))
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .map_err(ApiError::internal)?;

    Ok(Json(json!({ "path": picked })))
}

#[cfg(windows)]
fn run_native_dialog(mode: &str, initial_dir: &str, title: &str) -> Result<Option<String>, String> {
    use std::process::Command;

    let safe_title = title.replace('\'', "''");
    let safe_init = initial_dir.replace('\'', "''");

    let ps_script = if mode == "file" {
        format!(
            r#"
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form
$owner.TopMost = $true
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = '{safe_title}'
if ('{safe_init}' -and (Test-Path '{safe_init}')) {{ $dlg.InitialDirectory = '{safe_init}' }}
$res = $dlg.ShowDialog($owner)
$owner.Dispose()
if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.FileName }}
"#
        )
    } else {
        format!(
            r#"
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form
$owner.TopMost = $true
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = '{safe_title}'
$dlg.UseDescriptionForTitle = $true
if ('{safe_init}' -and (Test-Path '{safe_init}')) {{ $dlg.SelectedPath = '{safe_init}' }}
$res = $dlg.ShowDialog($owner)
$owner.Dispose()
if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $dlg.SelectedPath }}
"#
        )
    };

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &ps_script])
        .output()
        .map_err(|e| format!("Failed to open OS picker: {}", e))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let selected = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(selected))
    }
}

#[cfg(target_os = "macos")]
fn run_native_dialog(mode: &str, _initial_dir: &str, title: &str) -> Result<Option<String>, String> {
    use std::process::Command;
    let safe_title = title.replace('"', "\\\"");
    let script = if mode == "file" {
        format!("POSIX path of (choose file with prompt \"{}\")", safe_title)
    } else {
        format!("POSIX path of (choose folder with prompt \"{}\")", safe_title)
    };
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if s.is_empty() { None } else { Some(s) })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_native_dialog(mode: &str, _initial_dir: &str, title: &str) -> Result<Option<String>, String> {
    use std::process::Command;
    let mut args = vec!["--file-selection", "--title", title];
    if mode != "file" {
        args.push("--directory");
    }
    let out = Command::new("zenity")
        .args(&args)
        .output()
        .map_err(|e| format!("zenity unavailable: {}", e))?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if s.is_empty() { None } else { Some(s) })
}

fn list_system_drives() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for letter in b'A'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            if Path::new(&root).exists() {
                drives.push(root);
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}

fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}
