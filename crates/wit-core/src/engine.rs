use crate::diff::{
    build_partial_patch, compute_file_diff, guess_mime, is_likely_binary, magic_hex_prefix,
};
use crate::error::{WitError, WitResult};
use crate::graph::compute_graph_layout;
use crate::models::*;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Hybrid Git engine combining `gitoxide` (`gix`) for low-latency in-process reads
/// with `git` CLI for complete porcelain parity (partial clones, rebase, submodules, signing).
#[derive(Debug, Clone, Default)]
pub struct GitEngine;

impl GitEngine {
    pub fn new() -> Self {
        Self
    }

    fn git_cmd(repo_path: Option<&Path>) -> Command {
        let mut cmd = Command::new("git");
        if let Some(p) = repo_path {
            cmd.current_dir(p);
        }
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        cmd.env("LC_ALL", "C");
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    pub async fn run_git(&self, repo_path: &Path, args: &[&str]) -> WitResult<String> {
        let output = Self::git_cmd(Some(repo_path))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;

        if !output.status.success() {
            return Err(WitError::GitCommand {
                cmd: format!("git {}", args.join(" ")),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub async fn run_git_bytes(&self, repo_path: &Path, args: &[&str]) -> WitResult<Vec<u8>> {
        let output = Self::git_cmd(Some(repo_path))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;

        if !output.status.success() {
            return Err(WitError::GitCommand {
                cmd: format!("git {}", args.join(" ")),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(output.stdout)
    }

    pub async fn run_git_with_stdin(
        &self,
        repo_path: &Path,
        args: &[&str],
        stdin_data: &[u8],
    ) -> WitResult<String> {
        let mut child = Self::git_cmd(Some(repo_path))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(stdin_data).await?;
            stdin.shutdown().await?;
        }

        let output = child.wait_with_output().await?;
        if !output.status.success() {
            return Err(WitError::GitCommand {
                cmd: format!("git {}", args.join(" ")),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Initialize a brand-new local Git repository
    pub async fn init_repo(&self, path: &Path, default_branch: Option<&str>) -> WitResult<RepoInfo> {
        tokio::fs::create_dir_all(path).await?;
        let branch = default_branch.unwrap_or("main");
        self.run_git(path, &["init", "-b", branch]).await?;
        self.inspect_repo(path).await
    }

    /// Inspect repository metadata using `gix` for fast local discovery + config inspection.
    pub async fn inspect_repo(&self, repo_path: &Path) -> WitResult<RepoInfo> {
        let path_buf = repo_path.to_path_buf();
        let gix_meta = tokio::task::spawn_blocking(move || -> WitResult<_> {
            let repo = gix::discover(&path_buf)
                .map_err(|e| WitError::InvalidRepo(format!("{}: {}", path_buf.display(), e)))?;
            let workdir = repo
                .work_dir()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| repo.git_dir().to_path_buf());
            let git_dir = repo.git_dir().to_path_buf();
            let is_bare = repo.is_bare();

            let mut head_branch = None;
            let mut head_sha = None;
            let mut is_detached = false;
            if let Ok(head) = repo.head() {
                if let Some(name) = head.referent_name() {
                    head_branch = Some(name.shorten().to_string());
                } else {
                    is_detached = true;
                }
                if let Some(id) = head.id() {
                    head_sha = Some(id.to_string());
                }
            }

            // Detect partial clone filter from git config (remote.*.partialclonefilter)
            let cfg = repo.config_snapshot();
            let mut partial_filter: Option<String> = None;
            for remote_name in repo.remote_names() {
                let key = format!("remote.{}.partialclonefilter", remote_name);
                if let Some(val) = cfg.string(&key) {
                    partial_filter = Some(val.to_string());
                    break;
                }
            }

            let state = detect_repo_state(&git_dir);
            Ok((workdir, head_branch, head_sha, is_detached, is_bare, partial_filter, state))
        })
        .await
        .map_err(|e| WitError::Other(e.to_string()))??;

        let (workdir, head_branch, head_sha, is_detached, is_bare, partial_filter, state) = gix_meta;
        let name = workdir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| workdir.to_string_lossy().to_string());

        let remotes = self.remotes(&workdir).await.unwrap_or_default();
        let (ahead, behind) = self.ahead_behind(&workdir).await.unwrap_or((0, 0));

        Ok(RepoInfo {
            path: workdir.to_string_lossy().to_string(),
            name,
            head_branch,
            head_sha,
            is_detached,
            is_bare,
            is_partial_clone: partial_filter.is_some(),
            partial_filter,
            remotes,
            ahead,
            behind,
            state,
            total_commits_hint: None,
        })
    }

    async fn ahead_behind(&self, repo_path: &Path) -> WitResult<(usize, usize)> {
        let out = self
            .run_git(repo_path, &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"])
            .await?;
        let mut parts = out.split_whitespace();
        let ahead = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let behind = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        Ok((ahead, behind))
    }

    /// Clone a repository with streaming progress supporting:
    /// - `CloneMode::TreeOnly` (`--filter=blob:none`, or `--filter=tree:0` if `treeless` is set)
    /// - `CloneMode::FullData` (full local clone)
    pub async fn clone_repo(
        &self,
        job_id: String,
        req: CloneRequest,
        progress_tx: mpsc::Sender<CloneProgress>,
    ) -> WitResult<PathBuf> {
        if req.url.trim().is_empty() || req.destination.trim().is_empty() {
            return Err(WitError::InvalidArgument(
                "Repository URL and destination path are required".into(),
            ));
        }

        let mut args: Vec<String> = vec!["clone".into(), "--progress".into()];

        match req.mode {
            CloneMode::TreeOnly => {
                if req.treeless {
                    args.push("--filter=tree:0".into());
                } else {
                    args.push("--filter=blob:none".into());
                }
            }
            CloneMode::FullData => {}
        }

        if let Some(depth) = req.depth {
            if depth > 0 {
                args.push("--depth".into());
                args.push(depth.to_string());
            }
        }
        if let Some(ref branch) = req.branch {
            if !branch.trim().is_empty() {
                args.push("--branch".into());
                args.push(branch.trim().to_string());
            }
        }
        if req.recurse_submodules {
            args.push("--recurse-submodules".into());
        }

        args.push(req.url.trim().to_string());
        args.push(req.destination.trim().to_string());

        let mode_label = match (req.mode, req.treeless) {
            (CloneMode::TreeOnly, true) => "Treeless partial clone (--filter=tree:0)",
            (CloneMode::TreeOnly, false) => "Tree info only (--filter=blob:none)",
            (CloneMode::FullData, _) => "Full data clone",
        };

        let _ = progress_tx
            .send(CloneProgress {
                job_id: job_id.clone(),
                stage: "starting".into(),
                percent: Some(0),
                message: format!("Starting {} from {}", mode_label, req.url),
                done: false,
                success: false,
                repo_path: None,
                error: None,
            })
            .await;

        let mut child = Self::git_cmd(None)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        let stderr = child.stderr.take().ok_or_else(|| WitError::Other("Missing stderr".into()))?;
        let mut reader = BufReader::new(stderr);
        let pct_re = Regex::new(r"(\d{1,3})%").unwrap();
        let mut last_err_lines: Vec<String> = Vec::new();
        let mut buf = Vec::new();

        // Git writes progress updates separated by '\r' or '\n'
        let mut byte = [0u8; 1];
        while let Ok(n) = reader.read(&mut byte).await {
            if n == 0 {
                break;
            }
            if byte[0] == b'\r' || byte[0] == b'\n' {
                if !buf.is_empty() {
                    let line = String::from_utf8_lossy(&buf).trim().to_string();
                    buf.clear();
                    if !line.is_empty() {
                        let percent = pct_re
                            .captures(&line)
                            .and_then(|c| c.get(1))
                            .and_then(|m| m.as_str().parse::<u8>().ok())
                            .map(|p| p.min(100));
                        let stage = classify_clone_stage(&line);
                        last_err_lines.push(line.clone());
                        if last_err_lines.len() > 12 {
                            last_err_lines.remove(0);
                        }
                        let _ = progress_tx
                            .send(CloneProgress {
                                job_id: job_id.clone(),
                                stage: stage.into(),
                                percent,
                                message: line,
                                done: false,
                                success: false,
                                repo_path: None,
                                error: None,
                            })
                            .await;
                    }
                }
            } else {
                buf.push(byte[0]);
            }
        }

        let status = child.wait().await?;
        let dest_path = PathBuf::from(req.destination.trim());
        if status.success() {
            let abs = std::fs::canonicalize(&dest_path).unwrap_or(dest_path.clone());
            let clean = strip_windows_verbatim_prefix(&abs);
            let _ = progress_tx
                .send(CloneProgress {
                    job_id,
                    stage: "complete".into(),
                    percent: Some(100),
                    message: "Clone completed successfully".into(),
                    done: true,
                    success: true,
                    repo_path: Some(clean.to_string_lossy().to_string()),
                    error: None,
                })
                .await;
            Ok(clean)
        } else {
            let err_msg = last_err_lines.join("\n");
            let _ = progress_tx
                .send(CloneProgress {
                    job_id,
                    stage: "error".into(),
                    percent: None,
                    message: "Clone failed".into(),
                    done: true,
                    success: false,
                    repo_path: None,
                    error: Some(err_msg.clone()),
                })
                .await;
            Err(WitError::GitCommand {
                cmd: format!("git {}", args.join(" ")),
                stderr: err_msg,
            })
        }
    }

    /// Paginated topological commit graph with precomputed lanes & curved edges.
    pub async fn commit_graph(&self, repo_path: &Path, q: &CommitQuery) -> WitResult<CommitGraphPage> {
        let limit = q.limit.unwrap_or(200).clamp(1, 2000);
        let skip = q.skip.unwrap_or(0);
        let fetch_count = limit + 1;

        let mut args: Vec<String> = vec![
            "log".into(),
            "--topo-order".into(),
            format!("--max-count={}", fetch_count),
            format!("--skip={}", skip),
            "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e".into(),
        ];

        if let Some(ref branch) = q.branch {
            if !branch.trim().is_empty() {
                args.push(branch.trim().to_string());
            } else if q.all_refs.unwrap_or(true) {
                args.push("--all".into());
            }
        } else if q.all_refs.unwrap_or(true) {
            args.push("--all".into());
        }

        if let Some(ref search) = q.search {
            if !search.trim().is_empty() {
                args.push(format!("--grep={}", search.trim()));
                args.push("-i".into());
            }
        }
        if let Some(ref author) = q.author {
            if !author.trim().is_empty() {
                args.push(format!("--author={}", author.trim()));
            }
        }
        if let Some(ref diff_regex) = q.diff_regex {
            if !diff_regex.trim().is_empty() {
                args.push(format!("-G{}", diff_regex.trim()));
            }
        }
        if let Some(ref path) = q.path {
            if !path.trim().is_empty() {
                args.push("--".into());
                args.push(path.trim().to_string());
            }
        }

        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let raw = match self.run_git(repo_path, &arg_refs).await {
            Ok(s) => s,
            Err(WitError::GitCommand { stderr, .. })
                if stderr.contains("does not have any commits yet") =>
            {
                return Ok(CommitGraphPage {
                    commits: Vec::new(),
                    has_more: false,
                    max_lanes: 1,
                });
            }
            Err(e) => return Err(e),
        };

        let mut commits = parse_commit_records(&raw);
        let has_more = commits.len() > limit;
        if has_more {
            commits.truncate(limit);
        }

        let max_lanes = compute_graph_layout(&mut commits);
        Ok(CommitGraphPage {
            commits,
            has_more,
            max_lanes,
        })
    }

    pub async fn commit_detail(&self, repo_path: &Path, sha: &str) -> WitResult<CommitDetail> {
        let meta_raw = self
            .run_git(
                repo_path,
                &[
                    "show",
                    "-s",
                    "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e",
                    sha,
                ],
            )
            .await?;

        let mut parsed = parse_commit_records(&meta_raw);
        let commit = parsed
            .pop()
            .ok_or_else(|| WitError::Other(format!("Commit not found: {}", sha)))?;

        // Changed files with status + numstat
        let status_raw = self
            .run_git(
                repo_path,
                &["diff-tree", "--no-commit-id", "--name-status", "-r", "-M", "--root", sha],
            )
            .await
            .unwrap_or_default();

        let numstat_raw = self
            .run_git(
                repo_path,
                &["diff-tree", "--no-commit-id", "--numstat", "-r", "-M", "--root", sha],
            )
            .await
            .unwrap_or_default();

        let mut numstat_map: HashMap<String, (usize, usize, bool)> = HashMap::new();
        for line in numstat_raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 3 {
                let path = cols.last().unwrap().to_string();
                let is_bin = cols[0] == "-" || cols[1] == "-";
                let adds = cols[0].parse().unwrap_or(0);
                let dels = cols[1].parse().unwrap_or(0);
                numstat_map.insert(path, (adds, dels, is_bin));
            }
        }

        let mut files = Vec::new();
        let mut total_adds = 0usize;
        let mut total_dels = 0usize;

        for line in status_raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let code = cols[0];
            let (status, old_path, path) = if code.starts_with('R') && cols.len() >= 3 {
                (FileChangeKind::Renamed, Some(cols[1].to_string()), cols[2].to_string())
            } else if code.starts_with('C') && cols.len() >= 3 {
                (FileChangeKind::Copied, Some(cols[1].to_string()), cols[2].to_string())
            } else {
                let st = match code.chars().next().unwrap_or('M') {
                    'A' => FileChangeKind::Added,
                    'D' => FileChangeKind::Deleted,
                    'T' => FileChangeKind::TypeChanged,
                    'U' => FileChangeKind::Unmerged,
                    _ => FileChangeKind::Modified,
                };
                (st, None, cols[1].to_string())
            };

            let (additions, deletions, is_binary) = numstat_map
                .get(&path)
                .copied()
                .unwrap_or((0, 0, false));
            total_adds += additions;
            total_dels += deletions;

            files.push(CommitFileChange {
                path,
                old_path,
                status,
                additions,
                deletions,
                is_binary,
            });
        }

        let stats = DiffStats {
            additions: total_adds,
            deletions: total_dels,
            files_changed: files.len(),
        };

        Ok(CommitDetail {
            commit,
            files,
            stats,
        })
    }

    /// Working tree & staging area status via `git status --porcelain=v2 --branch -uall`
    pub async fn status(&self, repo_path: &Path) -> WitResult<RepoStatus> {
        let raw = self
            .run_git(repo_path, &["status", "--porcelain=v2", "--branch", "-uall"])
            .await?;

        let mut st = RepoStatus::default();
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("# branch.head ") {
                if rest != "(detached)" {
                    st.branch = Some(rest.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
                st.upstream = Some(rest.to_string());
            } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
                for tok in rest.split_whitespace() {
                    if let Some(a) = tok.strip_prefix('+') {
                        st.ahead = a.parse().unwrap_or(0);
                    } else if let Some(b) = tok.strip_prefix('-') {
                        st.behind = b.parse().unwrap_or(0);
                    }
                }
            } else if let Some(path) = line.strip_prefix("? ") {
                st.untracked.push(StatusEntry {
                    path: path.to_string(),
                    old_path: None,
                    status: FileChangeKind::Untracked,
                });
            } else if line.starts_with("u ") {
                // Unmerged / conflict entry: 10 space-separated fields before path
                let parts: Vec<&str> = line.splitn(11, ' ').collect();
                if parts.len() == 11 {
                    st.conflicted.push(StatusEntry {
                        path: parts[10].to_string(),
                        old_path: None,
                        status: FileChangeKind::Unmerged,
                    });
                }
            } else if line.starts_with("1 ") {
                let parts: Vec<&str> = line.splitn(9, ' ').collect();
                if parts.len() == 9 {
                    let xy = parts[1].as_bytes();
                    let path = parts[8].to_string();
                    if xy.len() == 2 {
                        if xy[0] != b'.' {
                            st.staged.push(StatusEntry {
                                path: path.clone(),
                                old_path: None,
                                status: char_to_change_kind(xy[0] as char),
                            });
                        }
                        if xy[1] != b'.' {
                            st.unstaged.push(StatusEntry {
                                path,
                                old_path: None,
                                status: char_to_change_kind(xy[1] as char),
                            });
                        }
                    }
                }
            } else if line.starts_with("2 ") {
                let parts: Vec<&str> = line.splitn(10, ' ').collect();
                if parts.len() == 10 {
                    let xy = parts[1].as_bytes();
                    let paths: Vec<&str> = parts[9].split('\t').collect();
                    let new_path = paths[0].to_string();
                    let old_path = paths.get(1).map(|s| s.to_string());
                    if xy.len() == 2 {
                        if xy[0] != b'.' {
                            st.staged.push(StatusEntry {
                                path: new_path.clone(),
                                old_path: old_path.clone(),
                                status: char_to_change_kind(xy[0] as char),
                            });
                        }
                        if xy[1] != b'.' {
                            st.unstaged.push(StatusEntry {
                                path: new_path,
                                old_path,
                                status: char_to_change_kind(xy[1] as char),
                            });
                        }
                    }
                }
            }
        }
        Ok(st)
    }

    /// Read raw blob content from:
    /// - `"WORKTREE"` (file on disk)
    /// - `"INDEX"` / `":0"` (staged index entry)
    /// - `":1"` / `":2"` / `":3"` (merge base / ours / theirs)
    /// - any Git rev (`"HEAD"`, `<sha>`, `<sha>^`, branch name)
    /// Uses `gix` fast-path for local commits/blobs, falling back to `git cat-file` (which also seamlessly lazy-fetches blobs in partial clones!).
    pub async fn read_blob(&self, repo_path: &Path, rev: &str, file_path: &str) -> WitResult<BlobPayload> {
        let bytes = match rev {
            "WORKTREE" => {
                let full = safe_repo_join(repo_path, file_path)?;
                tokio::fs::read(&full).await.unwrap_or_default()
            }
            "INDEX" => {
                let spec = format!(":0:{}", file_path);
                self.run_git_bytes(repo_path, &["cat-file", "-p", &spec])
                    .await
                    .unwrap_or_default()
            }
            ":1" | ":2" | ":3" | ":0" => {
                let spec = format!("{}:{}", rev, file_path);
                self.run_git_bytes(repo_path, &["cat-file", "-p", &spec])
                    .await
                    .unwrap_or_default()
            }
            "" | "EMPTY" => Vec::new(),
            _ => {
                // Try fast zero-spawn `gix` read first
                let rp = repo_path.to_path_buf();
                let spec = format!("{}:{}", rev, file_path);
                let spec_clone = spec.clone();
                let gix_bytes = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
                    let repo = gix::open(&rp).ok()?;
                    let id = repo.rev_parse_single(spec_clone.as_str()).ok()?;
                    let obj = id.object().ok()?;
                    if obj.kind == gix::object::Kind::Blob {
                        Some(obj.data.to_vec())
                    } else {
                        None
                    }
                })
                .await
                .ok()
                .flatten();

                match gix_bytes {
                    Some(b) => b,
                    None => self
                        .run_git_bytes(repo_path, &["cat-file", "-p", &spec])
                        .await
                        .unwrap_or_default(),
                }
            }
        };

        let mime_type = guess_mime(file_path, &bytes);
        let is_binary = is_likely_binary(&bytes);
        let magic_hex = magic_hex_prefix(&bytes);
        let size = bytes.len();

        Ok(BlobPayload {
            path: file_path.to_string(),
            rev: rev.to_string(),
            mime_type,
            is_binary,
            size,
            magic_hex,
            bytes,
        })
    }

    /// Compute rich line + word-level diff using pure-Rust `imara-diff`.
    pub async fn file_diff(
        &self,
        repo_path: &Path,
        path: &str,
        old_path: Option<&str>,
        old_ref: &str,
        new_ref: &str,
        context_lines: usize,
    ) -> WitResult<FileDiff> {
        let left_path = old_path.unwrap_or(path);
        let (old_blob, new_blob) = tokio::join!(
            self.read_blob(repo_path, old_ref, left_path),
            self.read_blob(repo_path, new_ref, path)
        );
        let old_bytes = old_blob.map(|b| b.bytes).unwrap_or_default();
        let new_bytes = new_blob.map(|b| b.bytes).unwrap_or_default();

        Ok(compute_file_diff(
            path,
            old_path.map(|s| s.to_string()),
            old_ref,
            new_ref,
            &old_bytes,
            &new_bytes,
            context_lines,
        ))
    }

    /// List repository tree entries at a given rev and subpath (instant even in Tree-Info-Only partial clones!)
    pub async fn list_tree(
        &self,
        repo_path: &Path,
        rev: &str,
        subpath: Option<&str>,
    ) -> WitResult<Vec<TreeEntry>> {
        let target = match subpath {
            Some(p) if !p.trim().is_empty() => format!("{}:{}", rev, p.trim_matches('/')),
            _ => rev.to_string(),
        };
        let raw = self.run_git(repo_path, &["ls-tree", "-l", &target]).await?;
        let prefix = subpath
            .map(|p| p.trim_matches('/').to_string())
            .filter(|p| !p.is_empty());

        let mut entries = Vec::new();
        for line in raw.lines() {
            let Some((meta, name)) = line.split_once('\t') else {
                continue;
            };
            let cols: Vec<&str> = meta.split_whitespace().collect();
            if cols.len() < 4 {
                continue;
            }
            let kind = cols[1].to_string();
            let sha = cols[2].to_string();
            let size = cols[3].parse::<u64>().ok();
            let full_path = match &prefix {
                Some(p) => format!("{}/{}", p, name),
                None => name.to_string(),
            };
            entries.push(TreeEntry {
                name: name.to_string(),
                path: full_path,
                kind,
                sha,
                size,
            });
        }
        entries.sort_by(|a, b| {
            let a_dir = a.kind == "tree";
            let b_dir = b.kind == "tree";
            b_dir.cmp(&a_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }

    // ---- Staging, Hunk/Line Patching & Committing ----

    pub async fn stage_files(&self, repo_path: &Path, paths: &[String]) -> WitResult<()> {
        if paths.is_empty() {
            self.run_git(repo_path, &["add", "-A"]).await?;
        } else {
            let mut args = vec!["add", "--"];
            for p in paths {
                args.push(p.as_str());
            }
            self.run_git(repo_path, &args).await?;
        }
        Ok(())
    }

    pub async fn unstage_files(&self, repo_path: &Path, paths: &[String]) -> WitResult<()> {
        if paths.is_empty() {
            let _ = self.run_git(repo_path, &["reset", "HEAD"]).await;
        } else {
            let mut args = vec!["reset", "HEAD", "--"];
            for p in paths {
                args.push(p.as_str());
            }
            // Fallback for unborn HEAD (initial commit): git rm --cached
            if self.run_git(repo_path, &args).await.is_err() {
                let mut rm_args = vec!["rm", "--cached", "--"];
                for p in paths {
                    rm_args.push(p.as_str());
                }
                self.run_git(repo_path, &rm_args).await?;
            }
        }
        Ok(())
    }

    pub async fn discard_files(&self, repo_path: &Path, paths: &[String], include_untracked: bool) -> WitResult<()> {
        if paths.is_empty() {
            return Err(WitError::InvalidArgument("Specify at least one path to discard".into()));
        }
        for p in paths {
            let res = self.run_git(repo_path, &["checkout", "--", p.as_str()]).await;
            if res.is_err() && include_untracked {
                let full = safe_repo_join(repo_path, p)?;
                if full.exists() {
                    if full.is_dir() {
                        tokio::fs::remove_dir_all(&full).await?;
                    } else {
                        tokio::fs::remove_file(&full).await?;
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn apply_hunk_or_lines(
        &self,
        repo_path: &Path,
        path: &str,
        hunk_index: usize,
        selected_lines: Option<&[usize]>,
        stage: bool,
    ) -> WitResult<()> {
        let (old_ref, new_ref) = if stage {
            ("INDEX", "WORKTREE")
        } else {
            ("HEAD", "INDEX")
        };
        let diff = self.file_diff(repo_path, path, None, old_ref, new_ref, 3).await?;
        let hunk = diff
            .hunks
            .get(hunk_index)
            .ok_or_else(|| WitError::InvalidArgument(format!("Hunk {} not found", hunk_index)))?;
        let patch = build_partial_patch(path, hunk, selected_lines, !stage);
        self.run_git_with_stdin(
            repo_path,
            &["apply", "--cached", "--unidiff-zero", "--recount"],
            patch.as_bytes(),
        )
        .await?;
        Ok(())
    }

    pub async fn commit(
        &self,
        repo_path: &Path,
        message: &str,
        amend: bool,
        sign: bool,
        allow_empty: bool,
    ) -> WitResult<String> {
        if message.trim().is_empty() {
            return Err(WitError::InvalidArgument("Commit message cannot be empty".into()));
        }
        let mut args = vec!["commit", "-m", message];
        if amend {
            args.push("--amend");
        }
        if sign {
            args.push("-S");
        }
        if allow_empty {
            args.push("--allow-empty");
        }
        self.run_git(repo_path, &args).await?;
        let sha = self.run_git(repo_path, &["rev-parse", "HEAD"]).await?;
        Ok(sha.trim().to_string())
    }

    // ---- Branches & Tags ----

    pub async fn branches(&self, repo_path: &Path) -> WitResult<Vec<BranchInfo>> {
        let raw = self
            .run_git(
                repo_path,
                &[
                    "for-each-ref",
                    "--sort=-committerdate",
                    "--format=%(refname)%09%(refname:short)%09%(HEAD)%09%(upstream:short)%09%(objectname)%09%(committerdate:unix)%09%(contents:subject)%09%(upstream:track)",
                    "refs/heads",
                    "refs/remotes",
                ],
            )
            .await?;

        let mut list = Vec::new();
        for line in raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 7 {
                continue;
            }
            let full_name = cols[0].to_string();
            let name = cols[1].to_string();
            if name.ends_with("/HEAD") {
                continue;
            }
            let is_remote = full_name.starts_with("refs/remotes/");
            let is_head = cols[2].trim() == "*";
            let upstream = if cols[3].is_empty() {
                None
            } else {
                Some(cols[3].to_string())
            };
            let target_sha = cols[4].to_string();
            let last_commit_time = cols[5].parse().unwrap_or(0);
            let last_commit_subject = cols[6].to_string();
            let track = cols.get(7).copied().unwrap_or("");
            let (ahead, behind) = parse_track_counts(track);

            list.push(BranchInfo {
                name,
                full_name,
                is_remote,
                is_head,
                upstream,
                target_sha,
                ahead,
                behind,
                last_commit_time,
                last_commit_subject,
            });
        }
        Ok(list)
    }

    pub async fn create_branch(
        &self,
        repo_path: &Path,
        name: &str,
        start_point: Option<&str>,
        checkout: bool,
    ) -> WitResult<()> {
        let mut args: Vec<&str> = if checkout {
            vec!["checkout", "-b", name]
        } else {
            vec!["branch", name]
        };
        if let Some(sp) = start_point {
            if !sp.trim().is_empty() {
                args.push(sp.trim());
            }
        }
        self.run_git(repo_path, &args).await?;
        Ok(())
    }

    pub async fn checkout(&self, repo_path: &Path, target: &str) -> WitResult<()> {
        self.run_git(repo_path, &["checkout", target]).await?;
        Ok(())
    }

    pub async fn delete_branch(&self, repo_path: &Path, name: &str, force: bool) -> WitResult<()> {
        let flag = if force { "-D" } else { "-d" };
        self.run_git(repo_path, &["branch", flag, name]).await?;
        Ok(())
    }

    pub async fn rename_branch(&self, repo_path: &Path, old_name: &str, new_name: &str) -> WitResult<()> {
        self.run_git(repo_path, &["branch", "-m", old_name, new_name]).await?;
        Ok(())
    }

    pub async fn tags(&self, repo_path: &Path) -> WitResult<Vec<TagInfo>> {
        let raw = self
            .run_git(
                repo_path,
                &[
                    "for-each-ref",
                    "--sort=-creatordate",
                    "--format=%(refname:short)%09%(objecttype)%09%(objectname)%09%(creatordate:unix)%09%(taggername)%09%(contents:subject)",
                    "refs/tags",
                ],
            )
            .await?;
        let mut tags = Vec::new();
        for line in raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 6 {
                continue;
            }
            tags.push(TagInfo {
                name: cols[0].to_string(),
                is_annotated: cols[1] == "tag",
                target_sha: cols[2].to_string(),
                date: cols[3].parse().unwrap_or(0),
                tagger: cols[4].to_string(),
                message: cols[5].to_string(),
            });
        }
        Ok(tags)
    }

    pub async fn create_tag(
        &self,
        repo_path: &Path,
        name: &str,
        target: Option<&str>,
        message: Option<&str>,
    ) -> WitResult<()> {
        let mut args = vec!["tag"];
        if let Some(msg) = message {
            if !msg.trim().is_empty() {
                args.push("-a");
                args.push(name);
                args.push("-m");
                args.push(msg);
            } else {
                args.push(name);
            }
        } else {
            args.push(name);
        }
        if let Some(t) = target {
            if !t.trim().is_empty() {
                args.push(t.trim());
            }
        }
        self.run_git(repo_path, &args).await?;
        Ok(())
    }

    pub async fn delete_tag(&self, repo_path: &Path, name: &str) -> WitResult<()> {
        self.run_git(repo_path, &["tag", "-d", name]).await?;
        Ok(())
    }

    // ---- Remotes, Fetch, Pull, Push ----

    pub async fn remotes(&self, repo_path: &Path) -> WitResult<Vec<RemoteInfo>> {
        let raw = self.run_git(repo_path, &["remote", "-v"]).await?;
        let mut map: HashMap<String, (String, String)> = HashMap::new();
        for line in raw.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let entry = map
                    .entry(parts[0].to_string())
                    .or_insert_with(|| (parts[1].to_string(), parts[1].to_string()));
                if parts[2].contains("fetch") {
                    entry.0 = parts[1].to_string();
                } else if parts[2].contains("push") {
                    entry.1 = parts[1].to_string();
                }
            }
        }
        let mut remotes: Vec<RemoteInfo> = map
            .into_iter()
            .map(|(name, (fetch_url, push_url))| RemoteInfo {
                name,
                fetch_url,
                push_url,
            })
            .collect();
        remotes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(remotes)
    }

    pub async fn add_remote(&self, repo_path: &Path, name: &str, url: &str) -> WitResult<()> {
        self.run_git(repo_path, &["remote", "add", name, url]).await?;
        Ok(())
    }

    pub async fn remove_remote(&self, repo_path: &Path, name: &str) -> WitResult<()> {
        self.run_git(repo_path, &["remote", "remove", name]).await?;
        Ok(())
    }

    pub async fn fetch(&self, repo_path: &Path, remote: Option<&str>, prune: bool) -> WitResult<String> {
        let mut args = vec!["fetch"];
        if prune {
            args.push("--prune");
        }
        if let Some(r) = remote {
            if !r.trim().is_empty() {
                args.push(r.trim());
            } else {
                args.push("--all");
            }
        } else {
            args.push("--all");
        }
        self.run_git(repo_path, &args).await
    }

    pub async fn pull(&self, repo_path: &Path, rebase: bool) -> WitResult<String> {
        let mut args = vec!["pull"];
        if rebase {
            args.push("--rebase");
        }
        self.run_git(repo_path, &args).await
    }

    pub async fn push(
        &self,
        repo_path: &Path,
        remote: Option<&str>,
        branch: Option<&str>,
        force_with_lease: bool,
        set_upstream: bool,
        tags: bool,
    ) -> WitResult<String> {
        let mut args = vec!["push"];
        if force_with_lease {
            args.push("--force-with-lease");
        }
        if set_upstream {
            args.push("-u");
        }
        if tags {
            args.push("--tags");
        }
        if let Some(r) = remote {
            if !r.trim().is_empty() {
                args.push(r.trim());
            }
        }
        if let Some(b) = branch {
            if !b.trim().is_empty() {
                args.push(b.trim());
            }
        }
        self.run_git(repo_path, &args).await
    }

    // ---- Merge, Cherry-Pick, Revert, Reset ----

    pub async fn merge(&self, repo_path: &Path, branch: &str, mode: &str) -> WitResult<String> {
        let mut args = vec!["merge"];
        match mode {
            "no-ff" => args.push("--no-ff"),
            "ff-only" => args.push("--ff-only"),
            "squash" => args.push("--squash"),
            _ => {}
        }
        args.push(branch);
        self.run_git(repo_path, &args).await
    }

    pub async fn merge_abort(&self, repo_path: &Path) -> WitResult<String> {
        self.run_git(repo_path, &["merge", "--abort"]).await
    }

    pub async fn cherry_pick(&self, repo_path: &Path, sha: &str) -> WitResult<String> {
        self.run_git(repo_path, &["cherry-pick", sha]).await
    }

    pub async fn revert(&self, repo_path: &Path, sha: &str) -> WitResult<String> {
        self.run_git(repo_path, &["revert", "--no-edit", sha]).await
    }

    pub async fn reset(&self, repo_path: &Path, target: &str, mode: &str) -> WitResult<String> {
        let flag = match mode {
            "soft" => "--soft",
            "hard" => "--hard",
            _ => "--mixed",
        };
        self.run_git(repo_path, &["reset", flag, target]).await
    }

    // ---- Stashes ----

    pub async fn stashes(&self, repo_path: &Path) -> WitResult<Vec<StashEntry>> {
        let raw = self
            .run_git(repo_path, &["stash", "list", "--format=%gd%x09%H%x09%ct%x09%gs"])
            .await
            .unwrap_or_default();
        let mut out = Vec::new();
        for (index, line) in raw.lines().enumerate() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 4 {
                out.push(StashEntry {
                    index,
                    ref_name: cols[0].to_string(),
                    sha: cols[1].to_string(),
                    time: cols[2].parse().unwrap_or(0),
                    message: cols[3].to_string(),
                });
            }
        }
        Ok(out)
    }

    pub async fn stash_push(
        &self,
        repo_path: &Path,
        message: Option<&str>,
        include_untracked: bool,
    ) -> WitResult<String> {
        let mut args = vec!["stash", "push"];
        if include_untracked {
            args.push("-u");
        }
        if let Some(m) = message {
            if !m.trim().is_empty() {
                args.push("-m");
                args.push(m.trim());
            }
        }
        self.run_git(repo_path, &args).await
    }

    pub async fn stash_action(&self, repo_path: &Path, action: &str, index: usize) -> WitResult<String> {
        let ref_name = format!("stash@{{{}}}", index);
        match action {
            "apply" => self.run_git(repo_path, &["stash", "apply", &ref_name]).await,
            "pop" => self.run_git(repo_path, &["stash", "pop", &ref_name]).await,
            "drop" => self.run_git(repo_path, &["stash", "drop", &ref_name]).await,
            _ => Err(WitError::InvalidArgument(format!("Unknown stash action: {}", action))),
        }
    }

    // ---- Worktrees & Submodules ----

    pub async fn worktrees(&self, repo_path: &Path) -> WitResult<Vec<WorktreeInfo>> {
        let raw = self.run_git(repo_path, &["worktree", "list", "--porcelain"]).await?;
        let mut list = Vec::new();
        let mut cur: Option<WorktreeInfo> = None;

        for line in raw.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                if let Some(wt) = cur.take() {
                    list.push(wt);
                }
                cur = Some(WorktreeInfo {
                    path: p.to_string(),
                    head_sha: String::new(),
                    branch: None,
                    is_main: list.is_empty(),
                    is_bare: false,
                    is_locked: false,
                    is_prunable: false,
                });
            } else if let Some(wt) = cur.as_mut() {
                if let Some(sha) = line.strip_prefix("HEAD ") {
                    wt.head_sha = sha.to_string();
                } else if let Some(br) = line.strip_prefix("branch ") {
                    wt.branch = Some(br.strip_prefix("refs/heads/").unwrap_or(br).to_string());
                } else if line == "bare" {
                    wt.is_bare = true;
                } else if line.starts_with("locked") {
                    wt.is_locked = true;
                } else if line.starts_with("prunable") {
                    wt.is_prunable = true;
                }
            }
        }
        if let Some(wt) = cur {
            list.push(wt);
        }
        Ok(list)
    }

    pub async fn worktree_add(
        &self,
        repo_path: &Path,
        dest: &str,
        branch: Option<&str>,
        new_branch: Option<&str>,
    ) -> WitResult<String> {
        let mut args = vec!["worktree", "add"];
        if let Some(nb) = new_branch {
            if !nb.trim().is_empty() {
                args.push("-b");
                args.push(nb.trim());
            }
        }
        args.push(dest);
        if let Some(b) = branch {
            if !b.trim().is_empty() {
                args.push(b.trim());
            }
        }
        self.run_git(repo_path, &args).await
    }

    pub async fn worktree_remove(&self, repo_path: &Path, path: &str, force: bool) -> WitResult<String> {
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(path);
        self.run_git(repo_path, &args).await
    }

    pub async fn submodules(&self, repo_path: &Path) -> WitResult<Vec<SubmoduleInfo>> {
        let raw = self
            .run_git(repo_path, &["submodule", "status"])
            .await
            .unwrap_or_default();
        let mut list = Vec::new();
        for line in raw.lines() {
            if line.len() < 42 {
                continue;
            }
            let prefix = line.chars().next().unwrap_or(' ');
            let status = match prefix {
                '-' => "uninitialized",
                '+' => "modified",
                'U' => "conflict",
                _ => "clean",
            }
            .to_string();
            let rest = line[1..].trim();
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() >= 2 {
                list.push(SubmoduleInfo {
                    sha: parts[0].to_string(),
                    path: parts[1].to_string(),
                    status,
                    describe: parts.get(2).copied().unwrap_or("").to_string(),
                });
            }
        }
        Ok(list)
    }

    pub async fn submodule_update(&self, repo_path: &Path) -> WitResult<String> {
        self.run_git(repo_path, &["submodule", "update", "--init", "--recursive"])
            .await
    }

    // ---- Reflog, Blame, Conflicts, Interactive Rebase, Bisect, Search ----

    pub async fn reflog(&self, repo_path: &Path, limit: usize) -> WitResult<Vec<ReflogEntry>> {
        let max_arg = format!("--max-count={}", limit.clamp(1, 500));
        let raw = self
            .run_git(
                repo_path,
                &["reflog", "show", &max_arg, "--format=%gd%x09%H%x09%h%x09%ct%x09%gs"],
            )
            .await
            .unwrap_or_default();

        let mut list = Vec::new();
        for line in raw.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 5 {
                let (action, msg) = cols[4]
                    .split_once(':')
                    .map(|(a, m)| (a.trim().to_string(), m.trim().to_string()))
                    .unwrap_or_else(|| ("ref".into(), cols[4].to_string()));
                list.push(ReflogEntry {
                    selector: cols[0].to_string(),
                    sha: cols[1].to_string(),
                    short_sha: cols[2].to_string(),
                    time: cols[3].parse().unwrap_or(0),
                    action,
                    message: msg,
                });
            }
        }
        Ok(list)
    }

    pub async fn blame(&self, repo_path: &Path, path: &str, rev: Option<&str>) -> WitResult<Vec<BlameLine>> {
        let mut args = vec!["blame", "--line-porcelain"];
        if let Some(r) = rev {
            if !r.trim().is_empty() && r != "WORKTREE" {
                args.push(r.trim());
            }
        }
        args.push("--");
        args.push(path);
        let raw = self.run_git(repo_path, &args).await?;

        let mut out = Vec::new();
        let mut sha = String::new();
        let mut author = String::new();
        let mut time: i64 = 0;
        let mut summary = String::new();
        let mut line_no: u32 = 0;

        for line in raw.lines() {
            if let Some(content) = line.strip_prefix('\t') {
                let short_sha = sha.chars().take(7).collect();
                out.push(BlameLine {
                    line_no,
                    sha: sha.clone(),
                    short_sha,
                    author: author.clone(),
                    time,
                    summary: summary.clone(),
                    content: content.to_string(),
                });
            } else if let Some(a) = line.strip_prefix("author ") {
                author = a.to_string();
            } else if let Some(t) = line.strip_prefix("author-time ") {
                time = t.parse().unwrap_or(0);
            } else if let Some(s) = line.strip_prefix("summary ") {
                summary = s.to_string();
            } else {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 && parts[0].len() == 40 && parts[0].chars().all(|c| c.is_ascii_hexdigit()) {
                    sha = parts[0].to_string();
                    line_no = parts[2].parse().unwrap_or(line_no + 1);
                }
            }
        }
        Ok(out)
    }

    pub async fn conflict_file(&self, repo_path: &Path, path: &str) -> WitResult<ConflictFile> {
        let (base, ours, theirs, working) = tokio::join!(
            self.read_blob(repo_path, ":1", path),
            self.read_blob(repo_path, ":2", path),
            self.read_blob(repo_path, ":3", path),
            self.read_blob(repo_path, "WORKTREE", path),
        );
        Ok(ConflictFile {
            path: path.to_string(),
            base: String::from_utf8_lossy(&base.map(|b| b.bytes).unwrap_or_default()).to_string(),
            ours: String::from_utf8_lossy(&ours.map(|b| b.bytes).unwrap_or_default()).to_string(),
            theirs: String::from_utf8_lossy(&theirs.map(|b| b.bytes).unwrap_or_default()).to_string(),
            working: String::from_utf8_lossy(&working.map(|b| b.bytes).unwrap_or_default()).to_string(),
        })
    }

    pub async fn resolve_conflict(
        &self,
        repo_path: &Path,
        path: &str,
        content: &str,
        stage_after: bool,
    ) -> WitResult<()> {
        let full = safe_repo_join(repo_path, path)?;
        tokio::fs::write(&full, content.as_bytes()).await?;
        if stage_after {
            self.stage_files(repo_path, &[path.to_string()]).await?;
        }
        Ok(())
    }

    /// Execute non-interactive `git rebase -i` driven by visual drag-and-drop todo list.
    pub async fn interactive_rebase(
        &self,
        repo_path: &Path,
        onto_sha: &str,
        items: &[InteractiveRebaseItem],
    ) -> WitResult<String> {
        if items.is_empty() {
            return Err(WitError::InvalidArgument("Rebase todo list cannot be empty".into()));
        }
        let dir = tempfile::tempdir()?;
        let todo_path = dir.path().join("todo.txt");
        let mut todo_content = String::new();
        for item in items {
            let act = match item.action.as_str() {
                "pick" | "reword" | "edit" | "squash" | "fixup" | "drop" => item.action.as_str(),
                _ => "pick",
            };
            todo_content.push_str(&format!("{} {} {}\n", act, item.sha, item.subject));
        }
        tokio::fs::write(&todo_path, &todo_content).await?;

        // Build cross-platform sequence editor command that replaces git's todo file with ours
        let todo_escaped = todo_path.to_string_lossy().replace('\\', "/");
        let seq_editor = format!("cp -f \"{}\" ", todo_escaped);

        let output = Self::git_cmd(Some(repo_path))
            .env("GIT_SEQUENCE_EDITOR", &seq_editor)
            .args(["rebase", "-i", onto_sha])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;

        if !output.status.success() {
            return Err(WitError::GitCommand {
                cmd: format!("git rebase -i {}", onto_sha),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub async fn rebase_action(&self, repo_path: &Path, action: &str) -> WitResult<String> {
        let flag = match action {
            "continue" => "--continue",
            "abort" => "--abort",
            "skip" => "--skip",
            _ => return Err(WitError::InvalidArgument(format!("Unknown rebase action: {}", action))),
        };
        self.run_git(repo_path, &["rebase", flag]).await
    }

    // ---- Bisect ----

    pub async fn bisect_status(&self, repo_path: &Path) -> WitResult<BisectState> {
        let git_dir_raw = self.run_git(repo_path, &["rev-parse", "--git-dir"]).await?;
        let git_dir = repo_path.join(git_dir_raw.trim());
        let active = git_dir.join("BISECT_LOG").exists();
        if !active {
            return Ok(BisectState {
                active: false,
                current_sha: None,
                log: Vec::new(),
            });
        }
        let current_sha = self.run_git(repo_path, &["rev-parse", "HEAD"]).await.ok().map(|s| s.trim().to_string());
        let log_raw = self.run_git(repo_path, &["bisect", "log"]).await.unwrap_or_default();
        Ok(BisectState {
            active: true,
            current_sha,
            log: log_raw.lines().map(|l| l.to_string()).collect(),
        })
    }

    pub async fn bisect_start(&self, repo_path: &Path, bad: &str, good: &str) -> WitResult<String> {
        self.run_git(repo_path, &["bisect", "start", bad, good]).await
    }

    pub async fn bisect_mark(&self, repo_path: &Path, verdict: &str) -> WitResult<String> {
        match verdict {
            "good" | "bad" | "skip" | "reset" => self.run_git(repo_path, &["bisect", verdict]).await,
            _ => Err(WitError::InvalidArgument(format!("Invalid bisect verdict: {}", verdict))),
        }
    }

    // ---- Search across codebase & commit history ----

    pub async fn search_repo(&self, repo_path: &Path, query: &str, max_hits: usize) -> WitResult<Vec<SearchHit>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut hits = Vec::new();
        let half = (max_hits / 2).max(10);

        // 1. Code search (`git grep -n -i`)
        if let Ok(grep_out) = self
            .run_git(
                repo_path,
                &["grep", "-n", "-i", "--max-count=5", "-I", query.trim()],
            )
            .await
        {
            for line in grep_out.lines().take(half) {
                let parts: Vec<&str> = line.splitn(3, ':').collect();
                if parts.len() == 3 {
                    hits.push(SearchHit {
                        kind: "code".into(),
                        path: Some(parts[0].to_string()),
                        line_no: parts[1].parse().ok(),
                        sha: None,
                        preview: parts[2].trim().chars().take(200).collect(),
                    });
                }
            }
        }

        // 2. Commit message search
        let max_arg = format!("--max-count={}", half);
        let grep_arg = format!("--grep={}", query.trim());
        if let Ok(log_out) = self
            .run_git(
                repo_path,
                &["log", "--all", &max_arg, "-i", &grep_arg, "--format=%H%x09%s"],
            )
            .await
        {
            for line in log_out.lines() {
                if let Some((sha, subj)) = line.split_once('\t') {
                    hits.push(SearchHit {
                        kind: "commit".into(),
                        path: None,
                        line_no: None,
                        sha: Some(sha.to_string()),
                        preview: subj.to_string(),
                    });
                }
            }
        }

        Ok(hits)
    }

    // ---- Automation Engine Helpers ----

    /// Returns map of `remote/branch -> tip_sha` for all remote tracking refs.
    pub async fn remote_refs(&self, repo_path: &Path) -> WitResult<HashMap<String, String>> {
        let raw = self
            .run_git(
                repo_path,
                &["for-each-ref", "--format=%(refname:short)%09%(objectname)", "refs/remotes"],
            )
            .await
            .unwrap_or_default();
        let mut map = HashMap::new();
        for line in raw.lines() {
            if let Some((name, sha)) = line.split_once('\t') {
                if !name.ends_with("/HEAD") {
                    map.insert(name.to_string(), sha.to_string());
                }
            }
        }
        Ok(map)
    }

    /// Lists commits reachable from `new_sha` but not from `old_sha`.
    pub async fn commits_between(
        &self,
        repo_path: &Path,
        old_sha: Option<&str>,
        new_sha: &str,
        limit: usize,
    ) -> WitResult<Vec<CommitNode>> {
        let range = match old_sha {
            Some(old) if !old.is_empty() && old != new_sha => format!("{}..{}", old, new_sha),
            _ => new_sha.to_string(),
        };
        let max_arg = format!("--max-count={}", limit);
        let raw = self
            .run_git(
                repo_path,
                &[
                    "log",
                    &max_arg,
                    "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e",
                    &range,
                ],
            )
            .await
            .unwrap_or_default();
        Ok(parse_commit_records(&raw))
    }

    pub async fn raw_commit_diff(&self, repo_path: &Path, sha: &str) -> WitResult<String> {
        self.run_git(repo_path, &["show", "--format=", "--patch", sha])
            .await
    }

    pub async fn commit_changed_files(&self, repo_path: &Path, sha: &str) -> WitResult<Vec<String>> {
        let raw = self
            .run_git(
                repo_path,
                &["diff-tree", "--no-commit-id", "--name-only", "-r", "--root", sha],
            )
            .await?;
        Ok(raw
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }

    // ---- v0.2 Power Capabilities: Compare Refs, File History, Insights, Patch Export, Safe Console Exec ----

    /// Compare any two refs (branches, tags, or commit SHAs): ahead/behind commits + changed files + diff stats.
    pub async fn compare_refs(&self, repo_path: &Path, base: &str, head: &str) -> WitResult<RefComparison> {
        if base.trim().is_empty() || head.trim().is_empty() {
            return Err(WitError::InvalidArgument("Both `base` and `head` refs are required".into()));
        }
        let base_s = base.trim();
        let head_s = head.trim();
        let range_ahead = format!("{base_s}..{head_s}");
        let range_behind = format!("{head_s}..{base_s}");

        let ahead_args = [
            "log",
            "--max-count=150",
            "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e",
            &range_ahead,
        ];
        let behind_args = [
            "log",
            "--max-count=150",
            "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e",
            &range_behind,
        ];
        let status_args = ["diff", "--name-status", "-M", base_s, head_s];
        let numstat_args = ["diff", "--numstat", "-M", base_s, head_s];

        let (ahead_raw, behind_raw, status_raw, numstat_raw) = tokio::join!(
            self.run_git(repo_path, &ahead_args),
            self.run_git(repo_path, &behind_args),
            self.run_git(repo_path, &status_args),
            self.run_git(repo_path, &numstat_args),
        );

        let ahead_commits = parse_commit_records(&ahead_raw.unwrap_or_default());
        let behind_commits = parse_commit_records(&behind_raw.unwrap_or_default());

        let mut numstat_map: HashMap<String, (usize, usize, bool)> = HashMap::new();
        for line in numstat_raw.unwrap_or_default().lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 3 {
                let path = cols.last().unwrap().to_string();
                let is_bin = cols[0] == "-" || cols[1] == "-";
                let adds = cols[0].parse().unwrap_or(0);
                let dels = cols[1].parse().unwrap_or(0);
                numstat_map.insert(path, (adds, dels, is_bin));
            }
        }

        let mut files = Vec::new();
        let mut total_adds = 0usize;
        let mut total_dels = 0usize;

        for line in status_raw?.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let code = cols[0];
            let (status, old_path, path) = if code.starts_with('R') && cols.len() >= 3 {
                (FileChangeKind::Renamed, Some(cols[1].to_string()), cols[2].to_string())
            } else if code.starts_with('C') && cols.len() >= 3 {
                (FileChangeKind::Copied, Some(cols[1].to_string()), cols[2].to_string())
            } else {
                let st = match code.chars().next().unwrap_or('M') {
                    'A' => FileChangeKind::Added,
                    'D' => FileChangeKind::Deleted,
                    'T' => FileChangeKind::TypeChanged,
                    _ => FileChangeKind::Modified,
                };
                (st, None, cols[1].to_string())
            };

            let (additions, deletions, is_binary) = numstat_map.get(&path).copied().unwrap_or((0, 0, false));
            total_adds += additions;
            total_dels += deletions;
            files.push(CommitFileChange {
                path,
                old_path,
                status,
                additions,
                deletions,
                is_binary,
            });
        }

        Ok(RefComparison {
            base: base.trim().to_string(),
            head: head.trim().to_string(),
            ahead_commits,
            behind_commits,
            stats: DiffStats {
                additions: total_adds,
                deletions: total_dels,
                files_changed: files.len(),
            },
            files,
        })
    }

    /// Commit history for a single file following renames (`git log --follow`).
    pub async fn file_history(&self, repo_path: &Path, path: &str, limit: usize) -> WitResult<Vec<CommitNode>> {
        let max_arg = format!("--max-count={}", limit.clamp(1, 300));
        let raw = self
            .run_git(
                repo_path,
                &[
                    "log",
                    "--follow",
                    &max_arg,
                    "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ct%x1f%s%x1f%b%x1f%D%x1e",
                    "--",
                    path,
                ],
            )
            .await
            .unwrap_or_default();
        Ok(parse_commit_records(&raw))
    }

    /// Fast repository pulse & analytics (52-week heatmap, contributors, weekday/hour rhythm, churn hotspots, language breakdown).
    pub async fn repo_insights(&self, repo_path: &Path) -> WitResult<RepoInsights> {
        let (log_res, churn_res, ls_res) = tokio::join!(
            self.run_git(
                repo_path,
                &["log", "--max-count=5000", "--format=%an%x1f%ae%x1f%at%x1f%ad", "--date=format:%Y-%m-%d|%w|%H"],
            ),
            self.run_git(
                repo_path,
                &["log", "--max-count=800", "--pretty=format:", "--name-only"],
            ),
            self.run_git(repo_path, &["ls-files"]),
        );

        let log_raw = log_res.unwrap_or_default();
        let mut total_commits = 0usize;
        let mut day_map: HashMap<String, usize> = HashMap::new();
        let mut weekday_counts = [0usize; 7];
        let mut hour_counts = [0usize; 24];
        let mut contrib_map: HashMap<String, ContributorStat> = HashMap::new();

        for line in log_raw.lines() {
            let parts: Vec<&str> = line.split('\x1f').collect();
            if parts.len() < 4 {
                continue;
            }
            total_commits += 1;
            let name = parts[0].to_string();
            let email = parts[1].to_string();
            let ts: i64 = parts[2].parse().unwrap_or(0);
            let date_parts: Vec<&str> = parts[3].split('|').collect();
            if date_parts.len() == 3 {
                *day_map.entry(date_parts[0].to_string()).or_insert(0) += 1;
                if let Ok(wd) = date_parts[1].parse::<usize>() {
                    if wd < 7 {
                        weekday_counts[wd] += 1;
                    }
                }
                if let Ok(hr) = date_parts[2].parse::<usize>() {
                    if hr < 24 {
                        hour_counts[hr] += 1;
                    }
                }
            }

            let key = email.to_ascii_lowercase();
            contrib_map
                .entry(key)
                .and_modify(|c| {
                    c.commits += 1;
                    if ts > c.last_commit_time {
                        c.last_commit_time = ts;
                    }
                    if ts < c.first_commit_time {
                        c.first_commit_time = ts;
                    }
                })
                .or_insert(ContributorStat {
                    name,
                    email,
                    commits: 1,
                    last_commit_time: ts,
                    first_commit_time: ts,
                });
        }

        let mut heatmap: Vec<DayActivity> = day_map
            .into_iter()
            .map(|(date, count)| DayActivity { date, count })
            .collect();
        heatmap.sort_by(|a, b| a.date.cmp(&b.date));

        let mut contributors: Vec<ContributorStat> = contrib_map.into_values().collect();
        contributors.sort_by(|a, b| b.commits.cmp(&a.commits));
        let total_contributors = contributors.len();
        contributors.truncate(20);

        // File churn hotspots
        let mut churn_map: HashMap<String, usize> = HashMap::new();
        for line in churn_res.unwrap_or_default().lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                *churn_map.entry(trimmed.to_string()).or_insert(0) += 1;
            }
        }
        let mut file_churn: Vec<FileChurn> = churn_map
            .into_iter()
            .map(|(path, touches)| FileChurn { path, touches })
            .collect();
        file_churn.sort_by(|a, b| b.touches.cmp(&a.touches).then_with(|| a.path.cmp(&b.path)));
        file_churn.truncate(15);

        // Language breakdown from tracked files
        let ls_raw = ls_res.unwrap_or_default();
        let mut lang_map: HashMap<&'static str, usize> = HashMap::new();
        let mut total_files = 0usize;
        for line in ls_raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            total_files += 1;
            let lang = classify_language(trimmed);
            *lang_map.entry(lang).or_insert(0) += 1;
        }
        let mut languages: Vec<LanguageStat> = lang_map
            .into_iter()
            .map(|(language, files)| LanguageStat {
                language: language.to_string(),
                files,
                percent: if total_files > 0 {
                    ((files as f32 / total_files as f32) * 1000.0).round() / 10.0
                } else {
                    0.0
                },
            })
            .collect();
        languages.sort_by(|a, b| b.files.cmp(&a.files));
        languages.truncate(10);

        Ok(RepoInsights {
            total_commits,
            total_contributors,
            total_files,
            heatmap,
            weekday_counts,
            hour_counts,
            contributors,
            file_churn,
            languages,
        })
    }

    /// Export a standard `.patch` for a single commit or a `base..head` range.
    pub async fn export_patch(
        &self,
        repo_path: &Path,
        rev: &str,
        base: Option<&str>,
    ) -> WitResult<String> {
        match base.filter(|b| !b.trim().is_empty()) {
            Some(b) => self.run_git(repo_path, &["diff", b.trim(), rev.trim()]).await,
            None => self.run_git(repo_path, &["format-patch", "--stdout", "-1", rev.trim()]).await,
        }
    }

    /// Returns the staged diff text (for AI / Smart Commit Message generation).
    pub async fn staged_diff_text(&self, repo_path: &Path) -> WitResult<String> {
        self.run_git(repo_path, &["diff", "--cached"]).await
    }

    /// Executes an explicit `git <args...>` command without invoking a shell and returns structured output + timing.
    pub async fn exec_safe_git(&self, repo_path: &Path, args: &[String]) -> WitResult<GitExecResult> {
        if args.is_empty() {
            return Err(WitError::InvalidArgument("Provide at least one git subcommand".into()));
        }
        let start = std::time::Instant::now();
        let output = Self::git_cmd(Some(repo_path))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;

        Ok(GitExecResult {
            command: format!("git {}", args.join(" ")),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            exit_code: output.status.code().unwrap_or(-1),
            duration_ms: start.elapsed().as_millis() as u64,
        })
    }
}

/// Ensures relative paths cannot escape the repository root via `..` or absolute paths.
fn safe_repo_join(repo_path: &Path, rel: &str) -> WitResult<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(WitError::InvalidArgument(format!("Absolute path not permitted: {}", rel)));
    }
    for comp in p.components() {
        if matches!(comp, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)) {
            return Err(WitError::InvalidArgument(format!("Path traversal not permitted: {}", rel)));
        }
    }
    Ok(repo_path.join(p))
}

fn classify_language(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "rs" => "Rust",
        "ts" | "tsx" | "mts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "svelte" => "Svelte",
        "vue" => "Vue",
        "go" => "Go",
        "py" => "Python",
        "css" | "scss" | "less" => "CSS",
        "html" | "htm" => "HTML",
        "json" => "JSON",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "md" | "mdx" => "Markdown",
        "c" | "h" => "C",
        "cpp" | "cc" | "cxx" | "hpp" => "C++",
        "java" => "Java",
        "cs" => "C#",
        "rb" => "Ruby",
        "php" => "PHP",
        "sql" => "SQL",
        "sh" | "bash" | "zsh" | "ps1" => "Shell",
        "svg" | "png" | "jpg" | "jpeg" | "webp" | "gif" => "Assets",
        _ => "Other",
    }
}

fn detect_repo_state(git_dir: &Path) -> RepoState {
    if git_dir.join("MERGE_HEAD").exists() {
        RepoState::Merging
    } else if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        RepoState::Rebasing
    } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
        RepoState::CherryPicking
    } else if git_dir.join("REVERT_HEAD").exists() {
        RepoState::Reverting
    } else if git_dir.join("BISECT_LOG").exists() {
        RepoState::Bisecting
    } else {
        RepoState::Clean
    }
}

fn classify_clone_stage(line: &str) -> &'static str {
    let lower = line.to_lowercase();
    if lower.contains("enumerating") {
        "enumerating"
    } else if lower.contains("counting") {
        "counting"
    } else if lower.contains("compressing") {
        "compressing"
    } else if lower.contains("receiving") {
        "receiving"
    } else if lower.contains("resolving") {
        "resolving"
    } else if lower.contains("updating") || lower.contains("checkout") {
        "checkout"
    } else {
        "cloning"
    }
}

fn strip_windows_verbatim_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

fn char_to_change_kind(c: char) -> FileChangeKind {
    match c {
        'A' => FileChangeKind::Added,
        'D' => FileChangeKind::Deleted,
        'R' => FileChangeKind::Renamed,
        'C' => FileChangeKind::Copied,
        'T' => FileChangeKind::TypeChanged,
        'U' => FileChangeKind::Unmerged,
        '?' => FileChangeKind::Untracked,
        _ => FileChangeKind::Modified,
    }
}

fn parse_track_counts(track: &str) -> (usize, usize) {
    let mut ahead = 0usize;
    let mut behind = 0usize;
    let cleaned = track.trim_matches(&['[', ']'][..]);
    for part in cleaned.split(',') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix("ahead ") {
            ahead = v.parse().unwrap_or(0);
        } else if let Some(v) = p.strip_prefix("behind ") {
            behind = v.parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}

fn parse_commit_records(raw: &str) -> Vec<CommitNode> {
    let mut commits = Vec::new();
    for rec in raw.split('\x1e') {
        let trimmed = rec.trim_matches(&['\n', '\r'][..]);
        if trimmed.is_empty() {
            continue;
        }
        let fields: Vec<&str> = trimmed.split('\x1f').collect();
        if fields.len() < 11 {
            continue;
        }
        let parents: Vec<String> = fields[2]
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let refs = parse_ref_decorations(fields[10]);

        commits.push(CommitNode {
            sha: fields[0].to_string(),
            short_sha: fields[1].to_string(),
            parents,
            author_name: fields[3].to_string(),
            author_email: fields[4].to_string(),
            author_time: fields[5].parse().unwrap_or(0),
            committer_name: fields[6].to_string(),
            committer_time: fields[7].parse().unwrap_or(0),
            subject: fields[8].to_string(),
            body: fields[9].trim().to_string(),
            refs,
            lane: 0,
            color_idx: 0,
            edges: Vec::new(),
            max_lanes: 1,
        });
    }
    commits
}

fn parse_ref_decorations(raw: &str) -> Vec<RefBadge> {
    let mut badges = Vec::new();
    for item in raw.split(',') {
        let t = item.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(branch) = t.strip_prefix("HEAD -> ") {
            badges.push(RefBadge {
                name: branch.to_string(),
                kind: RefKind::LocalBranch,
                is_head: true,
            });
        } else if t == "HEAD" {
            badges.push(RefBadge {
                name: "HEAD".to_string(),
                kind: RefKind::Head,
                is_head: true,
            });
        } else if let Some(tag) = t.strip_prefix("tag: ") {
            badges.push(RefBadge {
                name: tag.to_string(),
                kind: RefKind::Tag,
                is_head: false,
            });
        } else if t.contains('/') {
            badges.push(RefBadge {
                name: t.to_string(),
                kind: RefKind::RemoteBranch,
                is_head: false,
            });
        } else {
            badges.push(RefBadge {
                name: t.to_string(),
                kind: RefKind::LocalBranch,
                is_head: false,
            });
        }
    }
    badges
}
