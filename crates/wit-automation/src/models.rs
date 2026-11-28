use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationConfig {
    pub enabled: bool,
    pub fetch_interval_secs: u64,
    pub max_concurrent_jobs: usize,
    pub watch_fs: bool,
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            fetch_interval_secs: 60,
            max_concurrent_jobs: 2,
            watch_fs: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriggerKind {
    /// Fires when background auto-fetch discovers new commits on a remote branch
    RemoteFetch,
    /// Fires on new local commit
    LocalCommit,
    /// Fires on branch switch / merge
    BranchChange,
    /// Fires when working-tree files matching glob change
    FileChange,
    /// Fires on periodic timer interval
    Schedule,
    /// User-invoked macro button / keyboard shortcut
    ManualMacro,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuleConditions {
    /// Branch globs (e.g. `main`, `release/*`, `origin/main`)
    #[serde(default)]
    pub branch_globs: Vec<String>,
    /// File path globs (e.g. `src/auth/**`, `*.sql`, `Cargo.toml`)
    #[serde(default)]
    pub file_globs: Vec<String>,
    /// Regex matched against commit subject + body
    #[serde(default)]
    pub commit_message_regex: Option<String>,
    /// Regex matched against commit author name or email
    #[serde(default)]
    pub author_regex: Option<String>,
    /// Regex matched against added/removed diff lines (e.g. `(?i)(secret|DROP TABLE|TODO)`)
    #[serde(default)]
    pub diff_pattern_regex: Option<String>,
    /// For `Schedule` trigger: interval in seconds
    #[serde(default)]
    pub schedule_interval_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    OpenAiCompatible,
    Anthropic,
    Gemini,
    Ollama,
    CliAgent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkflowAction {
    /// Runs an external program safely using explicit argv array with `{{placeholder}}` expansion
    RunProgram {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        env: HashMap<String, String>,
        #[serde(default = "default_timeout")]
        timeout_secs: u64,
    },
    /// Triggers an AI agent (LLM API, local Ollama, or CLI agent) to review, comment, or verify
    AiAgent {
        name: String,
        provider: AiProvider,
        #[serde(default)]
        model: String,
        #[serde(default)]
        endpoint: Option<String>,
        /// Name of environment variable holding API key (never stored raw if preferred)
        #[serde(default)]
        api_key_env: Option<String>,
        /// Optional inline API key override
        #[serde(default)]
        api_key: Option<String>,
        /// For `CliAgent`: binary name (e.g. `claude`, `gemini`, `codex`, `python`)
        #[serde(default)]
        cli_command: Option<String>,
        #[serde(default)]
        cli_args: Vec<String>,
        prompt_template: String,
        #[serde(default = "default_true")]
        save_as_annotation: bool,
        #[serde(default = "default_true")]
        include_diff: bool,
        #[serde(default = "default_max_diff")]
        max_diff_chars: usize,
    },
    /// Sends an email via SMTP
    SendEmail {
        smtp_host: String,
        #[serde(default = "default_smtp_port")]
        smtp_port: u16,
        #[serde(default)]
        username: Option<String>,
        #[serde(default)]
        password_env: Option<String>,
        from: String,
        to: Vec<String>,
        subject_template: String,
        body_template: String,
    },
    /// Fires an HTTP webhook (Slack, Discord, Teams, CI server, custom API)
    Webhook {
        url: String,
        #[serde(default = "default_post")]
        method: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        body_template: String,
    },
    /// Pushes an in-app live notification banner / toast
    Notify {
        title_template: String,
        body_template: String,
        #[serde(default = "default_info")]
        severity: String,
    },
    /// Runs a Git command inside the repository
    GitAction {
        args: Vec<String>,
    },
}

fn default_timeout() -> u64 {
    60
}
fn default_true() -> bool {
    true
}
fn default_max_diff() -> usize {
    16_000
}
fn default_smtp_port() -> u16 {
    587
}
fn default_post() -> String {
    "POST".into()
}
fn default_info() -> String {
    "info".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// None means applies to all watched repositories
    #[serde(default)]
    pub repo_path: Option<String>,
    pub trigger: TriggerKind,
    #[serde(default)]
    pub conditions: RuleConditions,
    #[serde(default)]
    pub actions: Vec<WorkflowAction>,
    #[serde(default)]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventContext {
    pub repo_name: String,
    pub repo_path: String,
    pub trigger: TriggerKind,
    pub branch: String,
    pub remote: Option<String>,
    pub commit_sha: Option<String>,
    pub commit_short_sha: Option<String>,
    pub commit_author: Option<String>,
    pub commit_email: Option<String>,
    pub commit_subject: Option<String>,
    pub commit_message: Option<String>,
    pub changed_files: Vec<String>,
    pub diff_text: String,
    pub matched_pattern: Option<String>,
    pub matched_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionExecutionLog {
    pub action_index: usize,
    pub action_type: String,
    pub status: String, // "success" | "failed" | "dry_run"
    pub command_preview: String,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleRunRecord {
    pub id: String,
    pub rule_id: String,
    pub rule_name: String,
    pub repo_path: String,
    pub trigger: TriggerKind,
    pub commit_sha: Option<String>,
    pub branch: String,
    pub status: String, // "running" | "success" | "failed" | "skipped" | "dry_run"
    pub dry_run: bool,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub duration_ms: u64,
    pub logs: Vec<ActionExecutionLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiAnnotation {
    pub id: String,
    pub repo_path: String,
    pub commit_sha: String,
    pub file_path: Option<String>,
    pub line: Option<u32>,
    pub agent_name: String,
    pub severity: String, // "info" | "warning" | "critical" | "approved"
    pub summary: String,
    pub content_markdown: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionMatchReport {
    pub matched: bool,
    pub reasons: Vec<String>,
    pub matched_diff_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunResult {
    pub rule_id: String,
    pub rule_name: String,
    pub condition_report: ConditionMatchReport,
    pub resolved_placeholders: HashMap<String, String>,
    pub planned_actions: Vec<ActionExecutionLog>,
    pub executed_run: Option<RuleRunRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum LiveEvent {
    RepoChanged {
        repo_path: String,
        reason: String,
    },
    CloneProgress(wit_core::CloneProgress),
    AutomationRunUpdated(RuleRunRecord),
    AiAnnotationCreated(AiAnnotation),
    Notification {
        title: String,
        body: String,
        severity: String,
        repo_path: String,
    },
    SystemStats {
        rss_mb: f64,
        cpu_percent: f32,
        automation_enabled: bool,
        watched_repos: usize,
        uptime_secs: u64,
    },
    GitCommandLog {
        command: String,
        repo_path: String,
        duration_ms: u64,
        success: bool,
        summary: String,
        timestamp: i64,
    },
}
