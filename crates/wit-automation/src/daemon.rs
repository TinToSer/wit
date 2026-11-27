use crate::executor::RuleExecutor;
use crate::models::*;
use crate::store::WitStore;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, broadcast};
use tracing::{info, warn};
use wit_core::GitEngine;

pub struct AutomationDaemon {
    git: GitEngine,
    store: Arc<WitStore>,
    executor: Arc<RuleExecutor>,
    events: broadcast::Sender<LiveEvent>,
    watched_paths: Arc<Mutex<Vec<PathBuf>>>,
    watchers: Arc<Mutex<HashMap<PathBuf, RecommendedWatcher>>>,
    last_schedule_run: Arc<Mutex<HashMap<String, Instant>>>,
}

impl AutomationDaemon {
    pub fn new(
        git: GitEngine,
        store: Arc<WitStore>,
        events: broadcast::Sender<LiveEvent>,
    ) -> Arc<Self> {
        let executor = Arc::new(RuleExecutor::new(git.clone(), store.clone(), events.clone()));
        Arc::new(Self {
            git,
            store,
            executor,
            events,
            watched_paths: Arc::new(Mutex::new(Vec::new())),
            watchers: Arc::new(Mutex::new(HashMap::new())),
            last_schedule_run: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn executor(&self) -> Arc<RuleExecutor> {
        self.executor.clone()
    }

    pub fn watched_count(&self) -> usize {
        self.watched_paths.lock().map(|g| g.len()).unwrap_or(0)
    }

    /// Registers a repository for live filesystem watching & background automation fetch polling.
    pub fn watch_repo(self: &Arc<Self>, repo_path: PathBuf) {
        {
            let mut list = self.watched_paths.lock().unwrap();
            if list.contains(&repo_path) {
                return;
            }
            list.push(repo_path.clone());
        }

        let cfg = self.store.get_automation_config();
        if !cfg.watch_fs {
            return;
        }

        let daemon = self.clone();
        let rp = repo_path.clone();
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<String>>(64);

        let watcher_res = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                let rel_paths: Vec<String> = event
                    .paths
                    .iter()
                    .filter_map(|p| p.strip_prefix(&rp).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .filter(|s| !s.is_empty() && !s.starts_with(".git/"))
                    .collect();
                if !rel_paths.is_empty() {
                    let _ = tx.try_send(rel_paths);
                }
            }
        });

        if let Ok(mut watcher) = watcher_res {
            if watcher.watch(&repo_path, RecursiveMode::Recursive).is_ok() {
                self.watchers.lock().unwrap().insert(repo_path.clone(), watcher);

                let repo_str = repo_path.to_string_lossy().to_string();
                tokio::spawn(async move {
                    let mut pending_files: Vec<String> = Vec::new();
                    let mut last_notify = Instant::now() - Duration::from_secs(10);
                    loop {
                        tokio::select! {
                            Some(files) = rx.recv() => {
                                for f in files {
                                    if !pending_files.contains(&f) {
                                        pending_files.push(f);
                                    }
                                }
                                if last_notify.elapsed() >= Duration::from_millis(800) {
                                    last_notify = Instant::now();
                                    let _ = daemon.events.send(LiveEvent::RepoChanged {
                                        repo_path: repo_str.clone(),
                                        reason: "fs_change".into(),
                                    });
                                    let batch = std::mem::take(&mut pending_files);
                                    daemon.handle_fs_change(&repo_str, batch).await;
                                }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(900)), if !pending_files.is_empty() => {
                                last_notify = Instant::now();
                                let _ = daemon.events.send(LiveEvent::RepoChanged {
                                    repo_path: repo_str.clone(),
                                    reason: "fs_change".into(),
                                });
                                let batch = std::mem::take(&mut pending_files);
                                daemon.handle_fs_change(&repo_str, batch).await;
                            }
                            else => break,
                        }
                    }
                });
            }
        }
    }

    /// Starts the low-footprint background automation scheduler (auto-fetch + schedule rules).
    pub fn start_background_loop(self: &Arc<Self>) {
        let daemon = self.clone();
        tokio::spawn(async move {
            let mut last_fetch_tick = Instant::now() - Duration::from_secs(3600);

            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let cfg = daemon.store.get_automation_config();
                if !cfg.enabled {
                    continue;
                }

                let repos: Vec<PathBuf> = daemon.watched_paths.lock().unwrap().clone();
                if repos.is_empty() {
                    continue;
                }

                let sem = Arc::new(Semaphore::new(cfg.max_concurrent_jobs.max(1)));

                // 1. Periodic Auto-Fetch + RemoteFetch rule evaluation
                let fetch_interval = Duration::from_secs(cfg.fetch_interval_secs.max(10));
                if last_fetch_tick.elapsed() >= fetch_interval {
                    last_fetch_tick = Instant::now();
                    for repo in &repos {
                        let d = daemon.clone();
                        let rp = repo.clone();
                        let s = sem.clone();
                        tokio::spawn(async move {
                            let _permit = s.acquire().await;
                            d.poll_repo_remote_fetch(&rp).await;
                        });
                    }
                }

                // 2. Schedule-triggered rules
                let rules = daemon.store.list_rules();
                for rule in rules
                    .into_iter()
                    .filter(|r| r.enabled && r.trigger == TriggerKind::Schedule)
                {
                    let interval_secs = rule.conditions.schedule_interval_secs.unwrap_or(300).max(15);
                    let due = {
                        let map = daemon.last_schedule_run.lock().unwrap();
                        map.get(&rule.id)
                            .map(|t| t.elapsed() >= Duration::from_secs(interval_secs))
                            .unwrap_or(true)
                    };
                    if due {
                        daemon
                            .last_schedule_run
                            .lock()
                            .unwrap()
                            .insert(rule.id.clone(), Instant::now());
                        if let Some(target_repo) = rule
                            .repo_path
                            .as_ref()
                            .map(PathBuf::from)
                            .or_else(|| repos.first().cloned())
                        {
                            let d = daemon.clone();
                            tokio::spawn(async move {
                                d.fire_schedule_rule(&rule, &target_repo).await;
                            });
                        }
                    }
                }
            }
        });
    }

    async fn poll_repo_remote_fetch(&self, repo_path: &Path) {
        let repo_str = repo_path.to_string_lossy().to_string();
        let remotes = self.git.remotes(repo_path).await.unwrap_or_default();
        if remotes.is_empty() {
            return;
        }

        let before_refs = self.store.get_seen_remote_refs(&repo_str);
        if let Err(e) = self.git.fetch(repo_path, None, false).await {
            warn!("Auto-fetch failed for {}: {}", repo_str, e);
            return;
        }
        let after_refs = self.git.remote_refs(repo_path).await.unwrap_or_default();
        if after_refs.is_empty() {
            return;
        }

        // First-time baseline: record current SHAs without storm-triggering old history
        if before_refs.is_empty() {
            for (rname, sha) in &after_refs {
                let _ = self.store.set_seen_remote_ref(&repo_str, rname, sha);
            }
            return;
        }

        let rules: Vec<WorkflowRule> = self
            .store
            .list_rules()
            .into_iter()
            .filter(|r| r.enabled && r.trigger == TriggerKind::RemoteFetch)
            .collect();

        let repo_name = repo_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| repo_str.clone());

        let mut any_ref_changed = false;

        for (ref_name, new_sha) in after_refs {
            let old_sha = before_refs.get(&ref_name).map(|s| s.as_str());
            if old_sha == Some(new_sha.as_str()) {
                continue;
            }
            any_ref_changed = true;
            let _ = self.store.set_seen_remote_ref(&repo_str, &ref_name, &new_sha);

            if rules.is_empty() {
                continue;
            }

            let new_commits = self
                .git
                .commits_between(repo_path, old_sha, &new_sha, 20)
                .await
                .unwrap_or_default();

            let remote_name = ref_name.split('/').next().map(|s| s.to_string());

            for commit in new_commits {
                let changed_files = self
                    .git
                    .commit_changed_files(repo_path, &commit.sha)
                    .await
                    .unwrap_or_default();
                let diff_text = self
                    .git
                    .raw_commit_diff(repo_path, &commit.sha)
                    .await
                    .unwrap_or_default();

                let mut ctx = EventContext {
                    repo_name: repo_name.clone(),
                    repo_path: repo_str.clone(),
                    trigger: TriggerKind::RemoteFetch,
                    branch: ref_name.clone(),
                    remote: remote_name.clone(),
                    commit_sha: Some(commit.sha.clone()),
                    commit_short_sha: Some(commit.short_sha.clone()),
                    commit_author: Some(commit.author_name.clone()),
                    commit_email: Some(commit.author_email.clone()),
                    commit_subject: Some(commit.subject.clone()),
                    commit_message: Some(if commit.body.is_empty() {
                        commit.subject.clone()
                    } else {
                        format!("{}\n\n{}", commit.subject, commit.body)
                    }),
                    changed_files,
                    diff_text,
                    matched_pattern: None,
                    matched_lines: Vec::new(),
                };

                for rule in &rules {
                    let report = self.executor.evaluate_conditions(rule, &ctx);
                    if report.matched {
                        ctx.matched_pattern = rule.conditions.diff_pattern_regex.clone();
                        ctx.matched_lines = report.matched_diff_lines;
                        info!("Automation rule `{}` matched remote commit {} on {}", rule.name, commit.short_sha, ref_name);
                        self.executor.execute_rule(rule, &ctx, false).await;
                    }
                }
            }
        }

        if any_ref_changed {
            let _ = self.events.send(LiveEvent::RepoChanged {
                repo_path: repo_str,
                reason: "auto_fetch".into(),
            });
        }
    }

    async fn handle_fs_change(&self, repo_str: &str, changed_files: Vec<String>) {
        let cfg = self.store.get_automation_config();
        if !cfg.enabled {
            return;
        }
        let rules: Vec<WorkflowRule> = self
            .store
            .list_rules()
            .into_iter()
            .filter(|r| r.enabled && r.trigger == TriggerKind::FileChange)
            .collect();
        if rules.is_empty() {
            return;
        }

        let repo_path = Path::new(repo_str);
        let info = self.git.inspect_repo(repo_path).await.ok();
        let branch = info
            .as_ref()
            .and_then(|i| i.head_branch.clone())
            .unwrap_or_else(|| "HEAD".into());
        let repo_name = info
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| repo_str.to_string());

        let diff_text = self
            .git
            .run_git(repo_path, &["diff"])
            .await
            .unwrap_or_default();

        let mut ctx = EventContext {
            repo_name,
            repo_path: repo_str.to_string(),
            trigger: TriggerKind::FileChange,
            branch,
            remote: None,
            commit_sha: info.and_then(|i| i.head_sha),
            commit_short_sha: None,
            commit_author: None,
            commit_email: None,
            commit_subject: None,
            commit_message: None,
            changed_files,
            diff_text,
            matched_pattern: None,
            matched_lines: Vec::new(),
        };

        for rule in &rules {
            let report = self.executor.evaluate_conditions(rule, &ctx);
            if report.matched {
                ctx.matched_pattern = rule.conditions.diff_pattern_regex.clone();
                ctx.matched_lines = report.matched_diff_lines;
                self.executor.execute_rule(rule, &ctx, false).await;
            }
        }
    }

    /// Fires matching `LocalCommit` or `BranchChange` rules right after a user action in `wit`.
    pub async fn notify_local_event(&self, repo_path: &Path, trigger: TriggerKind, commit_sha: Option<String>) {
        let cfg = self.store.get_automation_config();
        if !cfg.enabled {
            return;
        }
        let rules: Vec<WorkflowRule> = self
            .store
            .list_rules()
            .into_iter()
            .filter(|r| r.enabled && r.trigger == trigger)
            .collect();
        if rules.is_empty() {
            return;
        }

        if let Ok(mut ctx) = self
            .build_context_for_commit(repo_path, trigger, commit_sha.as_deref())
            .await
        {
            for rule in &rules {
                let report = self.executor.evaluate_conditions(rule, &ctx);
                if report.matched {
                    ctx.matched_pattern = rule.conditions.diff_pattern_regex.clone();
                    ctx.matched_lines = report.matched_diff_lines;
                    self.executor.execute_rule(rule, &ctx, false).await;
                }
            }
        }
    }

    async fn fire_schedule_rule(&self, rule: &WorkflowRule, repo_path: &Path) {
        if let Ok(ctx) = self
            .build_context_for_commit(repo_path, TriggerKind::Schedule, None)
            .await
        {
            let report = self.executor.evaluate_conditions(rule, &ctx);
            if report.matched {
                self.executor.execute_rule(rule, &ctx, false).await;
            }
        }
    }

    /// Helper to construct a rich `EventContext` from any repository + commit SHA (used by Manual Macros, Dry-Run, LocalCommit).
    pub async fn build_context_for_commit(
        &self,
        repo_path: &Path,
        trigger: TriggerKind,
        commit_sha: Option<&str>,
    ) -> anyhow::Result<EventContext> {
        let info = self.git.inspect_repo(repo_path).await?;
        let target_sha = commit_sha
            .map(|s| s.to_string())
            .or_else(|| info.head_sha.clone());

        let (commit_node, changed_files, diff_text) = if let Some(ref sha) = target_sha {
            let detail = self.git.commit_detail(repo_path, sha).await.ok();
            let diff = self.git.raw_commit_diff(repo_path, sha).await.unwrap_or_default();
            let files = detail
                .as_ref()
                .map(|d| d.files.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default();
            (detail.map(|d| d.commit), files, diff)
        } else {
            (None, Vec::new(), String::new())
        };

        Ok(EventContext {
            repo_name: info.name,
            repo_path: info.path,
            trigger,
            branch: info.head_branch.unwrap_or_else(|| "HEAD".into()),
            remote: info.remotes.first().map(|r| r.name.clone()),
            commit_sha: commit_node.as_ref().map(|c| c.sha.clone()).or(target_sha),
            commit_short_sha: commit_node.as_ref().map(|c| c.short_sha.clone()),
            commit_author: commit_node.as_ref().map(|c| c.author_name.clone()),
            commit_email: commit_node.as_ref().map(|c| c.author_email.clone()),
            commit_subject: commit_node.as_ref().map(|c| c.subject.clone()),
            commit_message: commit_node.as_ref().map(|c| {
                if c.body.is_empty() {
                    c.subject.clone()
                } else {
                    format!("{}\n\n{}", c.subject, c.body)
                }
            }),
            changed_files,
            diff_text,
            matched_pattern: None,
            matched_lines: Vec::new(),
        })
    }
}
