use crate::models::AiProvider;
use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde_json::json;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct AiInvokeParams<'a> {
    pub provider: AiProvider,
    pub model: &'a str,
    pub endpoint: Option<&'a str>,
    pub api_key: Option<&'a str>,
    pub api_key_env: Option<&'a str>,
    pub cli_command: Option<&'a str>,
    pub cli_args: &'a [String],
    pub prompt: &'a str,
    pub repo_path: &'a Path,
}

#[derive(Debug, Clone)]
pub struct AiResponse {
    pub text: String,
    pub severity: String,
    pub summary: String,
}

pub async fn invoke_ai_agent(params: AiInvokeParams<'_>) -> Result<AiResponse> {
    let resolved_key = params
        .api_key
        .filter(|k| !k.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            params
                .api_key_env
                .filter(|e| !e.trim().is_empty())
                .and_then(|env_name| std::env::var(env_name).ok())
        });

    let text = match params.provider {
        AiProvider::CliAgent => {
            let cmd_bin = params
                .cli_command
                .filter(|c| !c.trim().is_empty())
                .context("CLI agent requires `cli_command` (e.g. claude, gemini, codex, python)")?;
            run_cli_agent(cmd_bin, params.cli_args, params.prompt, params.repo_path).await?
        }
        AiProvider::Ollama => {
            let base = params
                .endpoint
                .filter(|e| !e.trim().is_empty())
                .unwrap_or("http://127.0.0.1:11434");
            let url = format!("{}/api/generate", base.trim_end_matches('/'));
            let model = if params.model.is_empty() { "llama3.2" } else { params.model };
            let client = Client::builder().timeout(Duration::from_secs(120)).build()?;
            let resp = client
                .post(&url)
                .json(&json!({
                    "model": model,
                    "prompt": params.prompt,
                    "stream": false
                }))
                .send()
                .await
                .with_context(|| format!("Failed connecting to Ollama at {}", url))?;
            let status = resp.status();
            let body: serde_json::Value = resp.json().await?;
            if !status.is_success() {
                bail!("Ollama error ({}): {}", status, body);
            }
            body["response"].as_str().unwrap_or("").to_string()
        }
        AiProvider::OpenAiCompatible => {
            let url = params
                .endpoint
                .filter(|e| !e.trim().is_empty())
                .unwrap_or("https://api.openai.com/v1/chat/completions");
            let model = if params.model.is_empty() { "gpt-4o-mini" } else { params.model };
            let client = Client::builder().timeout(Duration::from_secs(120)).build()?;
            let mut req = client.post(url).json(&json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": "You are a concise, expert code review and repository automation AI agent integrated with the wit Git client."},
                    {"role": "user", "content": params.prompt}
                ]
            }));
            if let Some(key) = resolved_key {
                req = req.bearer_auth(key);
            }
            let resp = req.send().await?;
            let status = resp.status();
            let body: serde_json::Value = resp.json().await?;
            if !status.is_success() {
                bail!("OpenAI-compatible API error ({}): {}", status, body);
            }
            body["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or("")
                .to_string()
        }
        AiProvider::Anthropic => {
            let url = params
                .endpoint
                .filter(|e| !e.trim().is_empty())
                .unwrap_or("https://api.anthropic.com/v1/messages");
            let key = resolved_key.context("Anthropic requires API key or api_key_env")?;
            let model = if params.model.is_empty() {
                "claude-3-5-sonnet-latest"
            } else {
                params.model
            };
            let client = Client::builder().timeout(Duration::from_secs(120)).build()?;
            let resp = client
                .post(url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": model,
                    "max_tokens": 2048,
                    "messages": [{"role": "user", "content": params.prompt}]
                }))
                .send()
                .await?;
            let status = resp.status();
            let body: serde_json::Value = resp.json().await?;
            if !status.is_success() {
                bail!("Anthropic API error ({}): {}", status, body);
            }
            body["content"][0]["text"].as_str().unwrap_or("").to_string()
        }
        AiProvider::Gemini => {
            let key = resolved_key.context("Gemini requires API key or api_key_env")?;
            let model = if params.model.is_empty() {
                "gemini-2.5-flash"
            } else {
                params.model
            };
            let url = match params.endpoint.filter(|e| !e.trim().is_empty()) {
                Some(ep) => ep.to_string(),
                None => format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
                    model, key
                ),
            };
            let client = Client::builder().timeout(Duration::from_secs(120)).build()?;
            let resp = client
                .post(&url)
                .json(&json!({
                    "contents": [{"parts": [{"text": params.prompt}]}]
                }))
                .send()
                .await?;
            let status = resp.status();
            let body: serde_json::Value = resp.json().await?;
            if !status.is_success() {
                bail!("Gemini API error ({}): {}", status, body);
            }
            body["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string()
        }
    };

    let severity = infer_severity(&text);
    let summary = text
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("AI review completed")
        .chars()
        .take(140)
        .collect();

    Ok(AiResponse {
        text,
        severity,
        summary,
    })
}

async fn run_cli_agent(
    cmd_bin: &str,
    args: &[String],
    prompt: &str,
    repo_path: &Path,
) -> Result<String> {
    let mut cmd = Command::new(cmd_bin);
    cmd.args(args)
        .current_dir(repo_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to spawn AI CLI agent `{}`", cmd_bin))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let output = tokio::time::timeout(Duration::from_secs(180), child.wait_with_output())
        .await
        .context("AI CLI agent timed out after 180s")??;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() && stdout.trim().is_empty() {
        bail!("AI CLI agent exited with {}: {}", output.status, stderr.trim());
    }
    Ok(if stdout.trim().is_empty() { stderr } else { stdout })
}

fn infer_severity(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.contains("critical") || lower.contains("vulnerability") || lower.contains("security issue") || lower.contains("secret leaked") {
        "critical".into()
    } else if lower.contains("warning") || lower.contains("bug") || lower.contains("issue found") || lower.contains("risk") {
        "warning".into()
    } else if lower.contains("lgtm") || lower.contains("approved") || lower.contains("no issues") {
        "approved".into()
    } else {
        "info".into()
    }
}
