use crate::state::{ApiError, ApiResult, AppState};
use axum::extract::{Path as AxumPath, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use uuid::Uuid;
use wit_automation::template::available_placeholders;
use wit_automation::*;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/automation/config", get(get_config).post(save_config))
        .route("/automation/placeholders", get(list_placeholders))
        .route("/automation/presets", get(list_presets))
        .route("/automation/rules", get(list_rules).post(save_rule))
        .route("/automation/rules/{id}", delete(delete_rule))
        .route("/automation/rules/{id}/run", post(run_or_simulate_rule))
        .route("/automation/runs", get(list_runs))
        .route("/automation/annotations", get(list_annotations))
        .route("/automation/annotations/{id}", delete(delete_annotation))
        .route("/automation/ai/quick-review", post(quick_ai_review))
}

async fn get_config(State(state): State<AppState>) -> Json<AutomationConfig> {
    Json(state.store.get_automation_config())
}

async fn save_config(
    State(state): State<AppState>,
    Json(cfg): Json<AutomationConfig>,
) -> ApiResult<Json<AutomationConfig>> {
    state.store.save_automation_config(&cfg)?;
    Ok(Json(cfg))
}

async fn list_placeholders() -> Json<Vec<Value>> {
    let items = available_placeholders()
        .into_iter()
        .map(|(token, desc)| json!({ "token": token, "description": desc }))
        .collect();
    Json(items)
}

async fn list_rules(State(state): State<AppState>) -> Json<Vec<WorkflowRule>> {
    Json(state.store.list_rules())
}

async fn save_rule(
    State(state): State<AppState>,
    Json(mut rule): Json<WorkflowRule>,
) -> ApiResult<Json<WorkflowRule>> {
    let now = Utc::now().timestamp();
    if rule.id.trim().is_empty() {
        rule.id = Uuid::new_v4().to_string();
        rule.created_at = now;
    }
    rule.updated_at = now;
    state.store.upsert_rule(&rule)?;
    Ok(Json(rule))
}

async fn delete_rule(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    state.store.delete_rule(&id)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RunRuleReq {
    repo: String,
    commit_sha: Option<String>,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    force: bool,
}

async fn run_or_simulate_rule(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<RunRuleReq>,
) -> ApiResult<Json<DryRunResult>> {
    let rule = state
        .store
        .get_rule(&id)
        .ok_or_else(|| ApiError::not_found(format!("Rule not found: {}", id)))?;

    let rp = PathBuf::from(req.repo.trim());
    let ctx = state
        .daemon
        .build_context_for_commit(&rp, rule.trigger, req.commit_sha.as_deref())
        .await?;

    let result = state
        .daemon
        .executor()
        .simulate_or_execute(&rule, ctx, req.dry_run, req.force)
        .await;
    Ok(Json(result))
}

#[derive(Deserialize)]
struct RunsQuery {
    limit: Option<usize>,
}

async fn list_runs(
    State(state): State<AppState>,
    Query(q): Query<RunsQuery>,
) -> Json<Vec<RuleRunRecord>> {
    Json(state.store.list_runs(q.limit.unwrap_or(50).clamp(1, 200)))
}

#[derive(Deserialize)]
struct AnnotationsQuery {
    repo: Option<String>,
    commit_sha: Option<String>,
}

async fn list_annotations(
    State(state): State<AppState>,
    Query(q): Query<AnnotationsQuery>,
) -> Json<Vec<AiAnnotation>> {
    Json(
        state
            .store
            .list_annotations(q.repo.as_deref(), q.commit_sha.as_deref()),
    )
}

async fn delete_annotation(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    state.store.delete_annotation(&id)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct QuickAiReviewReq {
    repo: String,
    commit_sha: String,
    provider: AiProvider,
    model: String,
    endpoint: Option<String>,
    api_key: Option<String>,
    api_key_env: Option<String>,
    cli_command: Option<String>,
    #[serde(default)]
    cli_args: Vec<String>,
    prompt: Option<String>,
}

async fn quick_ai_review(
    State(state): State<AppState>,
    Json(req): Json<QuickAiReviewReq>,
) -> ApiResult<Json<AiAnnotation>> {
    let rp = PathBuf::from(req.repo.trim());
    let ctx = state
        .daemon
        .build_context_for_commit(&rp, TriggerKind::ManualMacro, Some(&req.commit_sha))
        .await?;

    let base_prompt = req.prompt.unwrap_or_else(|| {
        "Review this commit for bugs, security risks, performance regressions, and maintainability. Provide a clear summary and concise bullet points.".into()
    });
    let full_prompt = format!(
        "{}\n\nCommit: {} ({})\nAuthor: {}\nFiles: {}\n\nDiff:\n{}",
        base_prompt,
        ctx.commit_short_sha.as_deref().unwrap_or(""),
        ctx.commit_subject.as_deref().unwrap_or(""),
        ctx.commit_author.as_deref().unwrap_or(""),
        ctx.changed_files.join(", "),
        ctx.diff_text.chars().take(18_000).collect::<String>()
    );

    let resp = wit_automation::ai::invoke_ai_agent(wit_automation::ai::AiInvokeParams {
        provider: req.provider,
        model: &req.model,
        endpoint: req.endpoint.as_deref(),
        api_key: req.api_key.as_deref(),
        api_key_env: req.api_key_env.as_deref(),
        cli_command: req.cli_command.as_deref(),
        cli_args: &req.cli_args,
        prompt: &full_prompt,
        repo_path: &rp,
    })
    .await?;

    let ann = AiAnnotation {
        id: Uuid::new_v4().to_string(),
        repo_path: ctx.repo_path,
        commit_sha: req.commit_sha,
        file_path: ctx.changed_files.first().cloned(),
        line: None,
        agent_name: format!("{:?} ({})", req.provider, req.model),
        severity: resp.severity,
        summary: resp.summary,
        content_markdown: resp.text,
        created_at: Utc::now().timestamp(),
    };
    state.store.save_annotation(&ann)?;
    let _ = state.events.send(LiveEvent::AiAnnotationCreated(ann.clone()));
    Ok(Json(ann))
}

async fn list_presets() -> Json<Vec<WorkflowRule>> {
    Json(vec![
        WorkflowRule {
            id: String::new(),
            name: "Auto-Fetch Pattern → External Script".into(),
            description: "Fetches remote branches automatically; when a diff matches a pattern on main/release, launches an external script with commit & diff placeholders.".into(),
            enabled: true,
            repo_path: None,
            trigger: TriggerKind::RemoteFetch,
            conditions: RuleConditions {
                branch_globs: vec!["main".into(), "release/*".into()],
                file_globs: vec!["**/*.rs".into(), "**/*.ts".into(), "**/*.sql".into()],
                diff_pattern_regex: Some("(?i)(DROP TABLE|TODO|FIXME|API_KEY)".into()),
                ..Default::default()
            },
            actions: vec![
                WorkflowAction::RunProgram {
                    command: "python".into(),
                    args: vec![
                        "-c".into(),
                        "import sys; print('Alert on', sys.argv[1], sys.argv[2], 'files:', sys.argv[3])".into(),
                        "{{branch}}".into(),
                        "{{commit.short_sha}}".into(),
                        "{{files.changed}}".into(),
                    ],
                    cwd: None,
                    env: Default::default(),
                    timeout_secs: 60,
                },
                WorkflowAction::Notify {
                    title_template: "Pattern matched on {{branch}}".into(),
                    body_template: "Commit {{commit.short_sha}} by {{commit.author}}: {{commit.subject}}".into(),
                    severity: "warning".into(),
                },
            ],
            shortcut: None,
            created_at: 0,
            updated_at: 0,
        },
        WorkflowRule {
            id: String::new(),
            name: "AI Security & Code Review on Incoming Commits".into(),
            description: "Automatically triggers an AI agent (Ollama, Gemini, OpenAI, Anthropic, or CLI agent) to audit incoming remote commits and save review annotations inline in wit.".into(),
            enabled: true,
            repo_path: None,
            trigger: TriggerKind::RemoteFetch,
            conditions: RuleConditions {
                branch_globs: vec!["main".into(), "develop".into()],
                ..Default::default()
            },
            actions: vec![WorkflowAction::AiAgent {
                name: "AI Code Reviewer".into(),
                provider: AiProvider::Ollama,
                model: "llama3.2".into(),
                endpoint: Some("http://127.0.0.1:11434".into()),
                api_key_env: None,
                api_key: None,
                cli_command: None,
                cli_args: Vec::new(),
                prompt_template: "Review commit {{commit.short_sha}} ({{commit.subject}}) by {{commit.author}} on branch {{branch}}. Check for bugs, edge cases, and security issues.".into(),
                save_as_annotation: true,
                include_diff: true,
                max_diff_chars: 16_000,
            }],
            shortcut: None,
            created_at: 0,
            updated_at: 0,
        },
        WorkflowRule {
            id: String::new(),
            name: "Email & Webhook Alert on Critical Path Change".into(),
            description: "Sends an SMTP email and webhook alert whenever migration or auth files are modified.".into(),
            enabled: true,
            repo_path: None,
            trigger: TriggerKind::RemoteFetch,
            conditions: RuleConditions {
                file_globs: vec!["**/migrations/**".into(), "**/auth/**".into()],
                ..Default::default()
            },
            actions: vec![
                WorkflowAction::SendEmail {
                    smtp_host: "smtp.example.com".into(),
                    smtp_port: 587,
                    username: Some("alerts@example.com".into()),
                    password_env: Some("WIT_SMTP_PASSWORD".into()),
                    from: "wit-bot@example.com".into(),
                    to: vec!["team@example.com".into()],
                    subject_template: "[wit] Critical change in {{repo.name}} ({{commit.short_sha}})".into(),
                    body_template: "Branch: {{branch}}\nAuthor: {{commit.author}}\nSubject: {{commit.subject}}\nFiles:\n{{files.changed_lines}}".into(),
                },
            ],
            shortcut: None,
            created_at: 0,
            updated_at: 0,
        },
        WorkflowRule {
            id: String::new(),
            name: "1-Click Macro: Run Local Checks & Notify".into(),
            description: "Manual macro executable anytime from the Automation dashboard or Command Palette.".into(),
            enabled: true,
            repo_path: None,
            trigger: TriggerKind::ManualMacro,
            conditions: RuleConditions::default(),
            actions: vec![
                WorkflowAction::GitAction {
                    args: vec!["status".into(), "--short".into()],
                },
                WorkflowAction::Notify {
                    title_template: "Macro finished on {{repo.name}}".into(),
                    body_template: "Checked {{branch}} @ {{commit.short_sha}}".into(),
                    severity: "info".into(),
                },
            ],
            shortcut: Some("Ctrl+Shift+M".into()),
            created_at: 0,
            updated_at: 0,
        },
    ])
}
