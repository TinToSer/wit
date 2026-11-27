use crate::ai::{AiInvokeParams, invoke_ai_agent};
use crate::models::*;
use crate::store::WitStore;
use crate::template::{build_placeholder_map, expand_template};
use anyhow::{Context, Result, bail};
use chrono::Utc;
use globset::Glob;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use regex::Regex;
use reqwest::Client;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::broadcast;
use uuid::Uuid;
use wit_core::GitEngine;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct RuleExecutor {
    git: GitEngine,
    store: Arc<WitStore>,
    events: broadcast::Sender<LiveEvent>,
}

impl RuleExecutor {
    pub fn new(git: GitEngine, store: Arc<WitStore>, events: broadcast::Sender<LiveEvent>) -> Self {
        Self { git, store, events }
    }

    pub fn evaluate_conditions(
        &self,
        rule: &WorkflowRule,
        ctx: &EventContext,
    ) -> ConditionMatchReport {
        let mut reasons = Vec::new();
        let mut matched_diff_lines = Vec::new();
        let c = &rule.conditions;

        // 1. Repo scope filter
        if let Some(ref rule_repo) = rule.repo_path {
            if !rule_repo.trim().is_empty()
                && !normalize_path(rule_repo).eq_ignore_ascii_case(&normalize_path(&ctx.repo_path))
            {
                return ConditionMatchReport {
                    matched: false,
                    reasons: vec![format!("Repo mismatch: rule targets `{}`", rule_repo)],
                    matched_diff_lines,
                };
            }
        }

        // 2. Branch glob filter
        if !c.branch_globs.is_empty() {
            let short_branch = ctx
                .branch
                .split_once('/')
                .map(|(_, b)| b)
                .unwrap_or(&ctx.branch);
            let branch_ok = c.branch_globs.iter().any(|pat| {
                Glob::new(pat)
                    .map(|g| {
                        let m = g.compile_matcher();
                        m.is_match(&ctx.branch) || m.is_match(short_branch)
                    })
                    .unwrap_or(false)
            });
            if !branch_ok {
                return ConditionMatchReport {
                    matched: false,
                    reasons: vec![format!(
                        "Branch `{}` did not match {:?}",
                        ctx.branch, c.branch_globs
                    )],
                    matched_diff_lines,
                };
            }
            reasons.push(format!("Branch `{}` matched", ctx.branch));
        }

        // 3. File path glob filter
        if !c.file_globs.is_empty() {
            let mut matched_files = Vec::new();
            for f in &ctx.changed_files {
                let hit = c.file_globs.iter().any(|pat| {
                    Glob::new(pat)
                        .map(|g| g.compile_matcher().is_match(f))
                        .unwrap_or(false)
                });
                if hit {
                    matched_files.push(f.clone());
                }
            }
            if matched_files.is_empty() {
                return ConditionMatchReport {
                    matched: false,
                    reasons: vec![format!(
                        "No changed files matched globs {:?}",
                        c.file_globs
                    )],
                    matched_diff_lines,
                };
            }
            reasons.push(format!("{} file(s) matched file globs", matched_files.len()));
        }

        // 4. Commit message regex
        if let Some(ref pat) = c.commit_message_regex {
            if !pat.trim().is_empty() {
                let msg = ctx.commit_message.as_deref().unwrap_or("");
                match Regex::new(pat) {
                    Ok(re) if re.is_match(msg) => {
                        reasons.push(format!("Commit message matched /{}/", pat));
                    }
                    Ok(_) => {
                        return ConditionMatchReport {
                            matched: false,
                            reasons: vec![format!("Commit message did not match /{}/", pat)],
                            matched_diff_lines,
                        };
                    }
                    Err(e) => {
                        return ConditionMatchReport {
                            matched: false,
                            reasons: vec![format!("Invalid commit_message_regex: {}", e)],
                            matched_diff_lines,
                        };
                    }
                }
            }
        }

        // 5. Author regex
        if let Some(ref pat) = c.author_regex {
            if !pat.trim().is_empty() {
                let author_str = format!(
                    "{} <{}>",
                    ctx.commit_author.as_deref().unwrap_or(""),
                    ctx.commit_email.as_deref().unwrap_or("")
                );
                match Regex::new(pat) {
                    Ok(re) if re.is_match(&author_str) => {
                        reasons.push(format!("Author `{}` matched", author_str));
                    }
                    Ok(_) => {
                        return ConditionMatchReport {
                            matched: false,
                            reasons: vec![format!("Author `{}` did not match /{}/", author_str, pat)],
                            matched_diff_lines,
                        };
                    }
                    Err(e) => {
                        return ConditionMatchReport {
                            matched: false,
                            reasons: vec![format!("Invalid author_regex: {}", e)],
                            matched_diff_lines,
                        };
                    }
                }
            }
        }

        // 6. Diff content regex (scans added/removed lines in the diff!)
        if let Some(ref pat) = c.diff_pattern_regex {
            if !pat.trim().is_empty() {
                match Regex::new(pat) {
                    Ok(re) => {
                        for line in ctx.diff_text.lines() {
                            let is_changed_line = (line.starts_with('+') && !line.starts_with("+++"))
                                || (line.starts_with('-') && !line.starts_with("---"));
                            if is_changed_line && re.is_match(line) {
                                matched_diff_lines.push(line.to_string());
                                if matched_diff_lines.len() >= 25 {
                                    break;
                                }
                            }
                        }
                        if matched_diff_lines.is_empty() {
                            return ConditionMatchReport {
                                matched: false,
                                reasons: vec![format!("Diff lines did not match /{}/", pat)],
                                matched_diff_lines,
                            };
                        }
                        reasons.push(format!(
                            "Diff matched /{}/ on {} line(s)",
                            pat,
                            matched_diff_lines.len()
                        ));
                    }
                    Err(e) => {
                        return ConditionMatchReport {
                            matched: false,
                            reasons: vec![format!("Invalid diff_pattern_regex: {}", e)],
                            matched_diff_lines,
                        };
                    }
                }
            }
        }

        if reasons.is_empty() {
            reasons.push("All conditions satisfied (unfiltered trigger)".into());
        }

        ConditionMatchReport {
            matched: true,
            reasons,
            matched_diff_lines,
        }
    }

    /// Simulates or executes a rule against a concrete EventContext.
    pub async fn simulate_or_execute(
        &self,
        rule: &WorkflowRule,
        mut ctx: EventContext,
        dry_run: bool,
        force_run_even_if_unmatched: bool,
    ) -> DryRunResult {
        let report = self.evaluate_conditions(rule, &ctx);
        if !report.matched_diff_lines.is_empty() {
            ctx.matched_pattern = rule.conditions.diff_pattern_regex.clone();
            ctx.matched_lines = report.matched_diff_lines.clone();
        }

        let placeholder_map = build_placeholder_map(&ctx, &rule.name, Some("<temp-diff-file.patch>"));
        let planned_actions: Vec<ActionExecutionLog> = rule
            .actions
            .iter()
            .enumerate()
            .map(|(i, act)| preview_action(i, act, &placeholder_map))
            .collect();

        let executed_run = if !dry_run && (report.matched || force_run_even_if_unmatched) {
            Some(self.execute_rule(rule, &ctx, false).await)
        } else {
            None
        };

        DryRunResult {
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            condition_report: report,
            resolved_placeholders: placeholder_map,
            planned_actions,
            executed_run,
        }
    }

    pub async fn execute_rule(
        &self,
        rule: &WorkflowRule,
        ctx: &EventContext,
        dry_run: bool,
    ) -> RuleRunRecord {
        let start = Instant::now();
        let run_id = Uuid::new_v4().to_string();
        let started_at = Utc::now().timestamp();

        let mut record = RuleRunRecord {
            id: run_id.clone(),
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            repo_path: ctx.repo_path.clone(),
            trigger: ctx.trigger,
            commit_sha: ctx.commit_sha.clone(),
            branch: ctx.branch.clone(),
            status: "running".into(),
            dry_run,
            started_at,
            finished_at: None,
            duration_ms: 0,
            logs: Vec::new(),
        };

        let _ = self.store.save_run(&record);
        let _ = self.events.send(LiveEvent::AutomationRunUpdated(record.clone()));

        // Materialize diff temp file so external programs & CLI agents can inspect `{{diff.temp_file}}`
        let tmp_dir = tempfile::tempdir().ok();
        let diff_file_path = tmp_dir.as_ref().and_then(|d| {
            let p = d.path().join("wit_diff.patch");
            std::fs::write(&p, ctx.diff_text.as_bytes()).ok()?;
            Some(p.to_string_lossy().to_string())
        });

        let vars = build_placeholder_map(ctx, &rule.name, diff_file_path.as_deref());
        let mut any_failed = false;

        for (idx, action) in rule.actions.iter().enumerate() {
            let act_start = Instant::now();
            let log = if dry_run {
                preview_action(idx, action, &vars)
            } else {
                self.run_single_action(idx, action, ctx, &vars, act_start)
                    .await
            };
            if log.status == "failed" {
                any_failed = true;
            }
            record.logs.push(log);
            let _ = self.store.save_run(&record);
            let _ = self.events.send(LiveEvent::AutomationRunUpdated(record.clone()));
        }

        record.finished_at = Some(Utc::now().timestamp());
        record.duration_ms = start.elapsed().as_millis() as u64;
        record.status = if dry_run {
            "dry_run"
        } else if any_failed {
            "failed"
        } else {
            "success"
        }
        .into();

        let _ = self.store.save_run(&record);
        let _ = self.events.send(LiveEvent::AutomationRunUpdated(record.clone()));
        record
    }

    async fn run_single_action(
        &self,
        idx: usize,
        action: &WorkflowAction,
        ctx: &EventContext,
        vars: &std::collections::HashMap<String, String>,
        act_start: Instant,
    ) -> ActionExecutionLog {
        match action {
            WorkflowAction::RunProgram {
                command,
                args,
                cwd,
                env,
                timeout_secs,
            } => {
                let cmd_exp = expand_template(command, vars);
                let args_exp: Vec<String> = args.iter().map(|a| expand_template(a, vars)).collect();
                let preview = format!("{} {}", cmd_exp, args_exp.join(" "));
                let workdir = cwd
                    .as_deref()
                    .filter(|c| !c.trim().is_empty())
                    .map(|c| expand_template(c, vars))
                    .unwrap_or_else(|| ctx.repo_path.clone());

                let res = run_external_program(&cmd_exp, &args_exp, &workdir, env, vars, *timeout_secs).await;
                match res {
                    Ok((stdout, stderr, ok)) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "run_program".into(),
                        status: if ok { "success" } else { "failed" }.into(),
                        command_preview: preview,
                        stdout,
                        stderr,
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "run_program".into(),
                        status: "failed".into(),
                        command_preview: preview,
                        stdout: String::new(),
                        stderr: e.to_string(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                }
            }

            WorkflowAction::AiAgent {
                name,
                provider,
                model,
                endpoint,
                api_key_env,
                api_key,
                cli_command,
                cli_args,
                prompt_template,
                save_as_annotation,
                include_diff,
                max_diff_chars,
            } => {
                let mut prompt = expand_template(prompt_template, vars);
                if *include_diff && !ctx.diff_text.is_empty() && !prompt_template.contains("{{diff.preview}}") {
                    let clipped: String = ctx.diff_text.chars().take(*max_diff_chars).collect();
                    prompt.push_str("\n\n--- GIT DIFF ---\n");
                    prompt.push_str(&clipped);
                }
                let expanded_cli_args: Vec<String> = cli_args
                    .iter()
                    .map(|a| expand_template(a, vars))
                    .collect();

                let preview = format!("AI Agent `{}` ({:?} / {})", name, provider, model);
                let ai_res = invoke_ai_agent(AiInvokeParams {
                    provider: *provider,
                    model,
                    endpoint: endpoint.as_deref(),
                    api_key: api_key.as_deref(),
                    api_key_env: api_key_env.as_deref(),
                    cli_command: cli_command.as_deref(),
                    cli_args: &expanded_cli_args,
                    prompt: &prompt,
                    repo_path: Path::new(&ctx.repo_path),
                })
                .await;

                match ai_res {
                    Ok(resp) => {
                        if *save_as_annotation {
                            if let Some(ref sha) = ctx.commit_sha {
                                let ann = AiAnnotation {
                                    id: Uuid::new_v4().to_string(),
                                    repo_path: ctx.repo_path.clone(),
                                    commit_sha: sha.clone(),
                                    file_path: ctx.changed_files.first().cloned(),
                                    line: None,
                                    agent_name: name.clone(),
                                    severity: resp.severity.clone(),
                                    summary: resp.summary.clone(),
                                    content_markdown: resp.text.clone(),
                                    created_at: Utc::now().timestamp(),
                                };
                                let _ = self.store.save_annotation(&ann);
                                let _ = self.events.send(LiveEvent::AiAnnotationCreated(ann));
                            }
                        }
                        ActionExecutionLog {
                            action_index: idx,
                            action_type: "ai_agent".into(),
                            status: "success".into(),
                            command_preview: preview,
                            stdout: resp.text,
                            stderr: String::new(),
                            duration_ms: act_start.elapsed().as_millis() as u64,
                        }
                    }
                    Err(e) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "ai_agent".into(),
                        status: "failed".into(),
                        command_preview: preview,
                        stdout: String::new(),
                        stderr: e.to_string(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                }
            }

            WorkflowAction::SendEmail {
                smtp_host,
                smtp_port,
                username,
                password_env,
                from,
                to,
                subject_template,
                body_template,
            } => {
                let subject = expand_template(subject_template, vars);
                let body = expand_template(body_template, vars);
                let preview = format!("SMTP {}:{} -> {} ({})", smtp_host, smtp_port, to.join(", "), subject);

                let res = send_smtp_email(
                    smtp_host,
                    *smtp_port,
                    username.as_deref(),
                    password_env.as_deref(),
                    from,
                    to,
                    &subject,
                    &body,
                )
                .await;

                match res {
                    Ok(msg) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "send_email".into(),
                        status: "success".into(),
                        command_preview: preview,
                        stdout: msg,
                        stderr: String::new(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "send_email".into(),
                        status: "failed".into(),
                        command_preview: preview,
                        stdout: String::new(),
                        stderr: e.to_string(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                }
            }

            WorkflowAction::Webhook {
                url,
                method,
                headers,
                body_template,
            } => {
                let url_exp = expand_template(url, vars);
                let body_exp = expand_template(body_template, vars);
                let preview = format!("{} {}", method.to_uppercase(), url_exp);

                let res = send_webhook(&url_exp, method, headers, &body_exp, vars).await;
                match res {
                    Ok((status_code, resp_body)) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "webhook".into(),
                        status: if status_code < 400 { "success" } else { "failed" }.into(),
                        command_preview: preview,
                        stdout: format!("HTTP {}\n{}", status_code, resp_body),
                        stderr: String::new(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "webhook".into(),
                        status: "failed".into(),
                        command_preview: preview,
                        stdout: String::new(),
                        stderr: e.to_string(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                }
            }

            WorkflowAction::Notify {
                title_template,
                body_template,
                severity,
            } => {
                let title = expand_template(title_template, vars);
                let body = expand_template(body_template, vars);
                let _ = self.events.send(LiveEvent::Notification {
                    title: title.clone(),
                    body: body.clone(),
                    severity: severity.clone(),
                    repo_path: ctx.repo_path.clone(),
                });
                ActionExecutionLog {
                    action_index: idx,
                    action_type: "notify".into(),
                    status: "success".into(),
                    command_preview: format!("[{}] {}", severity, title),
                    stdout: body,
                    stderr: String::new(),
                    duration_ms: act_start.elapsed().as_millis() as u64,
                }
            }

            WorkflowAction::GitAction { args } => {
                let expanded: Vec<String> = args.iter().map(|a| expand_template(a, vars)).collect();
                let refs: Vec<&str> = expanded.iter().map(|s| s.as_str()).collect();
                let preview = format!("git {}", expanded.join(" "));
                match self.git.run_git(Path::new(&ctx.repo_path), &refs).await {
                    Ok(out) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "git_action".into(),
                        status: "success".into(),
                        command_preview: preview,
                        stdout: out,
                        stderr: String::new(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ActionExecutionLog {
                        action_index: idx,
                        action_type: "git_action".into(),
                        status: "failed".into(),
                        command_preview: preview,
                        stdout: String::new(),
                        stderr: e.to_string(),
                        duration_ms: act_start.elapsed().as_millis() as u64,
                    },
                }
            }
        }
    }
}

fn preview_action(
    idx: usize,
    action: &WorkflowAction,
    vars: &std::collections::HashMap<String, String>,
) -> ActionExecutionLog {
    let (action_type, preview, detail) = match action {
        WorkflowAction::RunProgram { command, args, .. } => {
            let cmd = expand_template(command, vars);
            let a: Vec<String> = args.iter().map(|x| expand_template(x, vars)).collect();
            ("run_program", format!("{} {}", cmd, a.join(" ")), format!("argv = {:?}", a))
        }
        WorkflowAction::AiAgent {
            name,
            provider,
            model,
            prompt_template,
            ..
        } => (
            "ai_agent",
            format!("AI Agent `{}` ({:?} / {})", name, provider, model),
            expand_template(prompt_template, vars),
        ),
        WorkflowAction::SendEmail {
            smtp_host,
            to,
            subject_template,
            ..
        } => (
            "send_email",
            format!("Email via {} to {}", smtp_host, to.join(", ")),
            expand_template(subject_template, vars),
        ),
        WorkflowAction::Webhook {
            url,
            method,
            body_template,
            ..
        } => (
            "webhook",
            format!("{} {}", method.to_uppercase(), expand_template(url, vars)),
            expand_template(body_template, vars),
        ),
        WorkflowAction::Notify {
            title_template,
            body_template,
            ..
        } => (
            "notify",
            expand_template(title_template, vars),
            expand_template(body_template, vars),
        ),
        WorkflowAction::GitAction { args } => {
            let a: Vec<String> = args.iter().map(|x| expand_template(x, vars)).collect();
            ("git_action", format!("git {}", a.join(" ")), String::new())
        }
    };

    ActionExecutionLog {
        action_index: idx,
        action_type: action_type.into(),
        status: "dry_run".into(),
        command_preview: preview,
        stdout: detail,
        stderr: String::new(),
        duration_ms: 0,
    }
}

async fn run_external_program(
    command: &str,
    args: &[String],
    cwd: &str,
    env: &std::collections::HashMap<String, String>,
    vars: &std::collections::HashMap<String, String>,
    timeout_secs: u64,
) -> Result<(String, String, bool)> {
    let mut cmd = Command::new(command);
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (k, v) in env {
        cmd.env(k, expand_template(v, vars));
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd
        .spawn()
        .with_context(|| format!("Failed to launch program `{}`", command))?;

    let output = tokio::time::timeout(
        Duration::from_secs(timeout_secs.clamp(5, 600)),
        child.wait_with_output(),
    )
    .await
    .context("Program execution timed out")??;

    Ok((
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.success(),
    ))
}

async fn send_webhook(
    url: &str,
    method: &str,
    headers: &std::collections::HashMap<String, String>,
    body: &str,
    vars: &std::collections::HashMap<String, String>,
) -> Result<(u16, String)> {
    let client = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let mut req = match method.to_uppercase().as_str() {
        "PUT" => client.put(url),
        "PATCH" => client.patch(url),
        "GET" => client.get(url),
        _ => client.post(url),
    };
    req = req.header("Content-Type", "application/json");
    for (k, v) in headers {
        req = req.header(k.as_str(), expand_template(v, vars));
    }
    if method.to_uppercase() != "GET" {
        req = req.body(body.to_string());
    }
    let resp = req.send().await?;
    let code = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    Ok((code, text))
}

async fn send_smtp_email(
    smtp_host: &str,
    smtp_port: u16,
    username: Option<&str>,
    password_env: Option<&str>,
    from: &str,
    to: &[String],
    subject: &str,
    body: &str,
) -> Result<String> {
    if to.is_empty() {
        bail!("Email action requires at least one recipient");
    }
    let mut builder = Message::builder()
        .from(from.parse().context("Invalid `from` email address")?)
        .subject(subject);
    for addr in to {
        builder = builder.to(addr.parse().with_context(|| format!("Invalid recipient `{}`", addr))?);
    }
    let email = builder.body(body.to_string())?;

    let mut transport_builder = if smtp_port == 465 {
        AsyncSmtpTransport::<Tokio1Executor>::relay(smtp_host)?
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(smtp_host)?
    }
    .port(smtp_port);

    if let Some(user) = username.filter(|u| !u.trim().is_empty()) {
        let pass = password_env
            .and_then(|env_k| std::env::var(env_k).ok())
            .unwrap_or_default();
        transport_builder = transport_builder.credentials(Credentials::new(user.to_string(), pass));
    }

    let mailer = transport_builder.build();
    mailer.send(email).await?;
    Ok(format!("Email sent to {}", to.join(", ")))
}

fn normalize_path(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_string()
}
