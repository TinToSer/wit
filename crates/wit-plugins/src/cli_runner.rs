use crate::models::{CompareRequest, ComparatorOutput, LoadedPlugin};
use anyhow::{Context, Result, bail};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Executes an external CLI / JSON-RPC comparator plugin.
/// Writes temporary `left` and `right` files, passes JSON metadata on stdin and replaces
/// `{{left}}`, `{{right}}`, `{{path}}` placeholders in `manifest.args`.
pub async fn run_cli_comparator(
    plugin: &LoadedPlugin,
    req: &CompareRequest,
) -> Result<ComparatorOutput> {
    let tmp = tempfile::tempdir()?;
    let file_name = std::path::Path::new(&req.file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file.bin");
    let left_path = tmp.path().join(format!("left_{}", file_name));
    let right_path = tmp.path().join(format!("right_{}", file_name));

    tokio::fs::write(&left_path, &req.left_bytes).await?;
    tokio::fs::write(&right_path, &req.right_bytes).await?;

    let left_str = left_path.to_string_lossy().to_string();
    let right_str = right_path.to_string_lossy().to_string();

    let expanded_args: Vec<String> = plugin
        .manifest
        .args
        .iter()
        .map(|a| {
            a.replace("{{left}}", &left_str)
                .replace("{{right}}", &right_str)
                .replace("{{path}}", &req.file_path)
        })
        .collect();

    let mut cmd = Command::new(&plugin.manifest.entry);
    cmd.args(&expanded_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(ref root) = plugin.root_dir {
        cmd.current_dir(root);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to spawn CLI comparator `{}`", plugin.manifest.entry))?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = serde_json::json!({
            "file_path": req.file_path,
            "left_file": left_str,
            "right_file": right_str,
            "left_label": req.left_label,
            "right_label": req.right_label,
        });
        let _ = stdin.write_all(payload.to_string().as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let output = tokio::time::timeout(Duration::from_secs(30), child.wait_with_output())
        .await
        .context("CLI comparator plugin timed out after 30s")??;

    // Many diff CLIs (like `diff`, `difft`) exit with status 1 when differences are found
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if stdout.trim().is_empty() && !output.status.success() {
        bail!("CLI comparator failed: {}", stderr.trim());
    }

    if let Ok(parsed) = serde_json::from_str::<ComparatorOutput>(&stdout) {
        Ok(parsed)
    } else if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
        Ok(ComparatorOutput::StructuredJson {
            summary: format!("{} completed", plugin.manifest.name),
            data: val,
        })
    } else {
        let escaped = stdout
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Ok(ComparatorOutput::Html {
            summary: format!("{} output", plugin.manifest.name),
            html: format!("<pre class=\"wit-cli-diff\">{}</pre>", escaped),
        })
    }
}
