use crate::state::{ApiError, ApiResult, AppState};
use axum::extract::{Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use uuid::Uuid;
use wit_automation::{LiveEvent, TriggerKind};
use wit_core::*;

pub fn router() -> Router<AppState> {
    Router::new()
        // Repository lifecycle
        .route("/repos/recent", get(list_recent_repos))
        .route("/repos/open", post(open_repo))
        .route("/repos/remove-recent", post(remove_recent_repo))
        .route("/repos/init", post(init_repo))
        .route("/repos/clone", post(clone_repo))
        // Read & inspect
        .route("/git/info", get(repo_info))
        .route("/git/graph", get(commit_graph))
        .route("/git/commit", get(commit_detail))
        .route("/git/status", get(repo_status))
        .route("/git/diff", get(file_diff))
        .route("/git/blob", get(read_blob_raw))
        .route("/git/blob-meta", get(read_blob_meta))
        .route("/git/tree", get(list_tree))
        .route("/git/branches", get(list_branches))
        .route("/git/tags", get(list_tags))
        .route("/git/remotes", get(list_remotes))
        .route("/git/stashes", get(list_stashes))
        .route("/git/worktrees", get(list_worktrees))
        .route("/git/submodules", get(list_submodules))
        .route("/git/reflog", get(list_reflog))
        .route("/git/blame", get(file_blame))
        .route("/git/conflict", get(conflict_file))
        .route("/git/bisect", get(bisect_status))
        .route("/git/search", get(search_repo))
        .route("/git/compare", get(compare_refs))
        .route("/git/file-history", get(file_history))
        .route("/git/insights", get(repo_insights))
        .route("/git/patch", get(export_patch))
        .route("/git/exec", post(exec_safe_git))
        // Staging & Commit
        .route("/git/stage", post(stage_files))
        .route("/git/unstage", post(unstage_files))
        .route("/git/discard", post(discard_files))
        .route("/git/stage-hunk", post(stage_hunk))
        .route("/git/commit", post(create_commit))
        // Branch, Tag, Remote, Sync
        .route("/git/branches/create", post(create_branch))
        .route("/git/branches/checkout", post(checkout))
        .route("/git/branches/delete", post(delete_branch))
        .route("/git/branches/rename", post(rename_branch))
        .route("/git/tags/create", post(create_tag))
        .route("/git/tags/delete", post(delete_tag))
        .route("/git/remotes/add", post(add_remote))
        .route("/git/remotes/remove", post(remove_remote))
        .route("/git/fetch", post(fetch_repo))
        .route("/git/pull", post(pull_repo))
        .route("/git/push", post(push_repo))
        // History rewriting & merge
        .route("/git/merge", post(merge_branch))
        .route("/git/merge/abort", post(merge_abort))
        .route("/git/cherry-pick", post(cherry_pick))
        .route("/git/revert", post(revert_commit))
        .route("/git/reset", post(reset_repo))
        .route("/git/conflict/resolve", post(resolve_conflict))
        .route("/git/rebase/interactive", post(interactive_rebase))
        .route("/git/rebase/action", post(rebase_action))
        // Stash, Worktree, Submodule, Bisect
        .route("/git/stashes/push", post(stash_push))
        .route("/git/stashes/action", post(stash_action))
        .route("/git/worktrees/add", post(worktree_add))
        .route("/git/worktrees/remove", post(worktree_remove))
        .route("/git/submodules/update", post(submodule_update))
        .route("/git/bisect/start", post(bisect_start))
        .route("/git/bisect/mark", post(bisect_mark))
}

#[derive(Deserialize)]
struct RepoParam {
    repo: String,
}

fn require_repo(repo: &str) -> ApiResult<PathBuf> {
    if repo.trim().is_empty() {
        return Err(ApiError::bad_request("Missing `repo` path parameter"));
    }
    Ok(PathBuf::from(repo.trim()))
}

// ---- Repository Lifecycle ----

async fn list_recent_repos(State(state): State<AppState>) -> Json<Value> {
    let items: Vec<Value> = state
        .store
        .list_recent_repos()
        .into_iter()
        .map(|(path, name, last_opened, watch_enabled)| {
            json!({
                "path": path,
                "name": name,
                "last_opened": last_opened,
                "watch_enabled": watch_enabled,
            })
        })
        .collect();
    Json(json!({
        "default_repo": state.default_repo.as_ref().map(|p| p.to_string_lossy().to_string()),
        "repos": items
    }))
}

#[derive(Deserialize)]
struct OpenRepoReq {
    path: String,
}

async fn open_repo(State(state): State<AppState>, Json(req): Json<OpenRepoReq>) -> ApiResult<Json<RepoInfo>> {
    let p = require_repo(&req.path)?;
    let info = state.git.inspect_repo(&p).await?;
    let _ = state.store.upsert_recent_repo(&info.path, &info.name);
    state.daemon.watch_repo(PathBuf::from(&info.path));
    Ok(Json(info))
}

async fn remove_recent_repo(
    State(state): State<AppState>,
    Json(req): Json<OpenRepoReq>,
) -> ApiResult<Json<Value>> {
    state.store.remove_recent_repo(&req.path)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct InitRepoReq {
    path: String,
    default_branch: Option<String>,
}

async fn init_repo(State(state): State<AppState>, Json(req): Json<InitRepoReq>) -> ApiResult<Json<RepoInfo>> {
    let p = require_repo(&req.path)?;
    let info = state.git.init_repo(&p, req.default_branch.as_deref()).await?;
    let _ = state.store.upsert_recent_repo(&info.path, &info.name);
    state.daemon.watch_repo(PathBuf::from(&info.path));
    Ok(Json(info))
}

async fn clone_repo(
    State(state): State<AppState>,
    Json(req): Json<CloneRequest>,
) -> ApiResult<Json<Value>> {
    let job_id = Uuid::new_v4().to_string();
    let job_id_ret = job_id.clone();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<CloneProgress>(64);

    let events = state.events.clone();
    let store = state.store.clone();
    let daemon = state.daemon.clone();
    let git = state.git.clone();

    // Forward streaming clone progress events over WebSocket
    tokio::spawn(async move {
        while let Some(prog) = rx.recv().await {
            if prog.done && prog.success {
                if let Some(ref rp) = prog.repo_path {
                    if let Ok(info) = git.inspect_repo(std::path::Path::new(rp)).await {
                        let _ = store.upsert_recent_repo(&info.path, &info.name);
                        daemon.watch_repo(PathBuf::from(&info.path));
                    }
                }
            }
            let _ = events.send(LiveEvent::CloneProgress(prog));
        }
    });

    let git_clone = state.git.clone();
    tokio::spawn(async move {
        let _ = git_clone.clone_repo(job_id, req, tx).await;
    });

    Ok(Json(json!({ "job_id": job_id_ret })))
}

// ---- Read Endpoints ----

async fn repo_info(State(state): State<AppState>, Query(p): Query<RepoParam>) -> ApiResult<Json<RepoInfo>> {
    let rp = require_repo(&p.repo)?;
    let info = state.git.inspect_repo(&rp).await?;
    state.daemon.watch_repo(PathBuf::from(&info.path));
    Ok(Json(info))
}

#[derive(Deserialize)]
struct GraphParams {
    repo: String,
    limit: Option<usize>,
    skip: Option<usize>,
    branch: Option<String>,
    search: Option<String>,
    author: Option<String>,
    path: Option<String>,
    diff_regex: Option<String>,
    all_refs: Option<bool>,
}

async fn commit_graph(
    State(state): State<AppState>,
    Query(q): Query<GraphParams>,
) -> ApiResult<Json<CommitGraphPage>> {
    let rp = require_repo(&q.repo)?;
    let cq = CommitQuery {
        limit: q.limit,
        skip: q.skip,
        branch: q.branch,
        search: q.search,
        author: q.author,
        path: q.path,
        diff_regex: q.diff_regex,
        all_refs: q.all_refs,
    };
    Ok(Json(state.git.commit_graph(&rp, &cq).await?))
}

#[derive(Deserialize)]
struct CommitParam {
    repo: String,
    sha: String,
}

async fn commit_detail(
    State(state): State<AppState>,
    Query(q): Query<CommitParam>,
) -> ApiResult<Json<CommitDetail>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(state.git.commit_detail(&rp, &q.sha).await?))
}

async fn repo_status(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<RepoStatus>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.status(&rp).await?))
}

#[derive(Deserialize)]
struct DiffParams {
    repo: String,
    path: String,
    old_path: Option<String>,
    old_ref: String,
    new_ref: String,
    context: Option<usize>,
}

async fn file_diff(
    State(state): State<AppState>,
    Query(q): Query<DiffParams>,
) -> ApiResult<Json<FileDiff>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(
        state
            .git
            .file_diff(
                &rp,
                &q.path,
                q.old_path.as_deref(),
                &q.old_ref,
                &q.new_ref,
                q.context.unwrap_or(3),
            )
            .await?,
    ))
}

#[derive(Deserialize)]
struct BlobParams {
    repo: String,
    rev: String,
    path: String,
}

async fn read_blob_raw(
    State(state): State<AppState>,
    Query(q): Query<BlobParams>,
) -> ApiResult<impl IntoResponse> {
    let rp = require_repo(&q.repo)?;
    let blob = state.git.read_blob(&rp, &q.rev, &q.path).await?;
    let ct = HeaderValue::from_str(&blob.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    Ok((StatusCode::OK, [(header::CONTENT_TYPE, ct)], blob.bytes))
}

async fn read_blob_meta(
    State(state): State<AppState>,
    Query(q): Query<BlobParams>,
) -> ApiResult<Json<Value>> {
    let rp = require_repo(&q.repo)?;
    let blob = state.git.read_blob(&rp, &q.rev, &q.path).await?;
    let text_preview = if !blob.is_binary {
        Some(String::from_utf8_lossy(&blob.bytes[..blob.bytes.len().min(512 * 1024)]).to_string())
    } else {
        None
    };
    Ok(Json(json!({
        "path": blob.path,
        "rev": blob.rev,
        "mime_type": blob.mime_type,
        "is_binary": blob.is_binary,
        "size": blob.size,
        "magic_hex": blob.magic_hex,
        "text": text_preview,
    })))
}

#[derive(Deserialize)]
struct TreeParams {
    repo: String,
    rev: Option<String>,
    subpath: Option<String>,
}

async fn list_tree(
    State(state): State<AppState>,
    Query(q): Query<TreeParams>,
) -> ApiResult<Json<Vec<TreeEntry>>> {
    let rp = require_repo(&q.repo)?;
    let rev = q.rev.as_deref().unwrap_or("HEAD");
    Ok(Json(state.git.list_tree(&rp, rev, q.subpath.as_deref()).await?))
}

async fn list_branches(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<BranchInfo>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.branches(&rp).await?))
}

async fn list_tags(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<TagInfo>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.tags(&rp).await?))
}

async fn list_remotes(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<RemoteInfo>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.remotes(&rp).await?))
}

async fn list_stashes(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<StashEntry>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.stashes(&rp).await?))
}

async fn list_worktrees(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<WorktreeInfo>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.worktrees(&rp).await?))
}

async fn list_submodules(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<Vec<SubmoduleInfo>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.submodules(&rp).await?))
}

#[derive(Deserialize)]
struct ReflogParams {
    repo: String,
    limit: Option<usize>,
}

async fn list_reflog(
    State(state): State<AppState>,
    Query(q): Query<ReflogParams>,
) -> ApiResult<Json<Vec<ReflogEntry>>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(state.git.reflog(&rp, q.limit.unwrap_or(100)).await?))
}

#[derive(Deserialize)]
struct BlameParams {
    repo: String,
    path: String,
    rev: Option<String>,
}

async fn file_blame(
    State(state): State<AppState>,
    Query(q): Query<BlameParams>,
) -> ApiResult<Json<Vec<BlameLine>>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(state.git.blame(&rp, &q.path, q.rev.as_deref()).await?))
}

#[derive(Deserialize)]
struct PathParam {
    repo: String,
    path: String,
}

async fn conflict_file(
    State(state): State<AppState>,
    Query(q): Query<PathParam>,
) -> ApiResult<Json<ConflictFile>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(state.git.conflict_file(&rp, &q.path).await?))
}

async fn bisect_status(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<BisectState>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.bisect_status(&rp).await?))
}

#[derive(Deserialize)]
struct SearchParams {
    repo: String,
    q: String,
    limit: Option<usize>,
}

async fn search_repo(
    State(state): State<AppState>,
    Query(p): Query<SearchParams>,
) -> ApiResult<Json<Vec<SearchHit>>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.search_repo(&rp, &p.q, p.limit.unwrap_or(80)).await?))
}

// ---- Write Endpoints ----

#[derive(Deserialize)]
struct FilesReq {
    repo: String,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    include_untracked: bool,
}

async fn stage_files(State(state): State<AppState>, Json(req): Json<FilesReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.stage_files(&rp, &req.paths).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn unstage_files(State(state): State<AppState>, Json(req): Json<FilesReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.unstage_files(&rp, &req.paths).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn discard_files(State(state): State<AppState>, Json(req): Json<FilesReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.discard_files(&rp, &req.paths, req.include_untracked).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct StageHunkReq {
    repo: String,
    path: String,
    hunk_index: usize,
    selected_lines: Option<Vec<usize>>,
    stage: bool,
}

async fn stage_hunk(State(state): State<AppState>, Json(req): Json<StageHunkReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state
        .git
        .apply_hunk_or_lines(&rp, &req.path, req.hunk_index, req.selected_lines.as_deref(), req.stage)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CommitReq {
    repo: String,
    message: String,
    #[serde(default)]
    amend: bool,
    #[serde(default)]
    sign: bool,
    #[serde(default)]
    allow_empty: bool,
}

async fn create_commit(State(state): State<AppState>, Json(req): Json<CommitReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let sha = state
        .git
        .commit(&rp, &req.message, req.amend, req.sign, req.allow_empty)
        .await?;
    let daemon = state.daemon.clone();
    let rp_clone = rp.clone();
    let sha_clone = sha.clone();
    tokio::spawn(async move {
        daemon
            .notify_local_event(&rp_clone, TriggerKind::LocalCommit, Some(sha_clone))
            .await;
    });
    let _ = state.events.send(LiveEvent::RepoChanged {
        repo_path: req.repo,
        reason: "commit".into(),
    });
    Ok(Json(json!({ "ok": true, "sha": sha })))
}

#[derive(Deserialize)]
struct CreateBranchReq {
    repo: String,
    name: String,
    start_point: Option<String>,
    #[serde(default = "default_true")]
    checkout: bool,
}
fn default_true() -> bool {
    true
}

async fn create_branch(State(state): State<AppState>, Json(req): Json<CreateBranchReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state
        .git
        .create_branch(&rp, &req.name, req.start_point.as_deref(), req.checkout)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TargetReq {
    repo: String,
    target: String,
}

async fn checkout(State(state): State<AppState>, Json(req): Json<TargetReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.checkout(&rp, &req.target).await?;
    let daemon = state.daemon.clone();
    let rp_clone = rp.clone();
    tokio::spawn(async move {
        daemon
            .notify_local_event(&rp_clone, TriggerKind::BranchChange, None)
            .await;
    });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct DeleteBranchReq {
    repo: String,
    name: String,
    #[serde(default)]
    force: bool,
}

async fn delete_branch(State(state): State<AppState>, Json(req): Json<DeleteBranchReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.delete_branch(&rp, &req.name, req.force).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RenameBranchReq {
    repo: String,
    old_name: String,
    new_name: String,
}

async fn rename_branch(State(state): State<AppState>, Json(req): Json<RenameBranchReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.rename_branch(&rp, &req.old_name, &req.new_name).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CreateTagReq {
    repo: String,
    name: String,
    target: Option<String>,
    message: Option<String>,
}

async fn create_tag(State(state): State<AppState>, Json(req): Json<CreateTagReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state
        .git
        .create_tag(&rp, &req.name, req.target.as_deref(), req.message.as_deref())
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct NameReq {
    repo: String,
    name: String,
}

async fn delete_tag(State(state): State<AppState>, Json(req): Json<NameReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.delete_tag(&rp, &req.name).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AddRemoteReq {
    repo: String,
    name: String,
    url: String,
}

async fn add_remote(State(state): State<AppState>, Json(req): Json<AddRemoteReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.add_remote(&rp, &req.name, &req.url).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_remote(State(state): State<AppState>, Json(req): Json<NameReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state.git.remove_remote(&rp, &req.name).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FetchReq {
    repo: String,
    remote: Option<String>,
    #[serde(default)]
    prune: bool,
}

async fn fetch_repo(State(state): State<AppState>, Json(req): Json<FetchReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.fetch(&rp, req.remote.as_deref(), req.prune).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct PullReq {
    repo: String,
    #[serde(default)]
    rebase: bool,
}

async fn pull_repo(State(state): State<AppState>, Json(req): Json<PullReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.pull(&rp, req.rebase).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct PushReq {
    repo: String,
    remote: Option<String>,
    branch: Option<String>,
    #[serde(default)]
    force_with_lease: bool,
    #[serde(default)]
    set_upstream: bool,
    #[serde(default)]
    tags: bool,
}

async fn push_repo(State(state): State<AppState>, Json(req): Json<PushReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state
        .git
        .push(
            &rp,
            req.remote.as_deref(),
            req.branch.as_deref(),
            req.force_with_lease,
            req.set_upstream,
            req.tags,
        )
        .await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct MergeReq {
    repo: String,
    branch: String,
    #[serde(default)]
    mode: String,
}

async fn merge_branch(State(state): State<AppState>, Json(req): Json<MergeReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.merge(&rp, &req.branch, &req.mode).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

async fn merge_abort(State(state): State<AppState>, Json(req): Json<RepoParam>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.merge_abort(&rp).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

async fn cherry_pick(State(state): State<AppState>, Json(req): Json<TargetReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.cherry_pick(&rp, &req.target).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

async fn revert_commit(State(state): State<AppState>, Json(req): Json<TargetReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.revert(&rp, &req.target).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct ResetReq {
    repo: String,
    target: String,
    mode: String,
}

async fn reset_repo(State(state): State<AppState>, Json(req): Json<ResetReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.reset(&rp, &req.target, &req.mode).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct ResolveConflictReq {
    repo: String,
    path: String,
    content: String,
    #[serde(default = "default_true")]
    stage_after: bool,
}

async fn resolve_conflict(
    State(state): State<AppState>,
    Json(req): Json<ResolveConflictReq>,
) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    state
        .git
        .resolve_conflict(&rp, &req.path, &req.content, req.stage_after)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct InteractiveRebaseReq {
    repo: String,
    onto_sha: String,
    items: Vec<InteractiveRebaseItem>,
}

async fn interactive_rebase(
    State(state): State<AppState>,
    Json(req): Json<InteractiveRebaseReq>,
) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.interactive_rebase(&rp, &req.onto_sha, &req.items).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct ActionReq {
    repo: String,
    action: String,
}

async fn rebase_action(State(state): State<AppState>, Json(req): Json<ActionReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.rebase_action(&rp, &req.action).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct StashPushReq {
    repo: String,
    message: Option<String>,
    #[serde(default)]
    include_untracked: bool,
}

async fn stash_push(State(state): State<AppState>, Json(req): Json<StashPushReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state
        .git
        .stash_push(&rp, req.message.as_deref(), req.include_untracked)
        .await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct StashActionReq {
    repo: String,
    action: String,
    index: usize,
}

async fn stash_action(State(state): State<AppState>, Json(req): Json<StashActionReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.stash_action(&rp, &req.action, req.index).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct WorktreeAddReq {
    repo: String,
    dest: String,
    branch: Option<String>,
    new_branch: Option<String>,
}

async fn worktree_add(State(state): State<AppState>, Json(req): Json<WorktreeAddReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state
        .git
        .worktree_add(&rp, &req.dest, req.branch.as_deref(), req.new_branch.as_deref())
        .await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct WorktreeRemoveReq {
    repo: String,
    path: String,
    #[serde(default)]
    force: bool,
}

async fn worktree_remove(
    State(state): State<AppState>,
    Json(req): Json<WorktreeRemoveReq>,
) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.worktree_remove(&rp, &req.path, req.force).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

async fn submodule_update(State(state): State<AppState>, Json(req): Json<RepoParam>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.submodule_update(&rp).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct BisectStartReq {
    repo: String,
    bad: String,
    good: String,
}

async fn bisect_start(State(state): State<AppState>, Json(req): Json<BisectStartReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.bisect_start(&rp, &req.bad, &req.good).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

#[derive(Deserialize)]
struct BisectMarkReq {
    repo: String,
    verdict: String,
}

async fn bisect_mark(State(state): State<AppState>, Json(req): Json<BisectMarkReq>) -> ApiResult<Json<Value>> {
    let rp = require_repo(&req.repo)?;
    let out = state.git.bisect_mark(&rp, &req.verdict).await?;
    Ok(Json(json!({ "ok": true, "output": out })))
}

// ---- v0.2 Compare Refs, File History, Insights, Patch Export, Safe Console Exec ----

#[derive(Deserialize)]
struct CompareParams {
    repo: String,
    base: String,
    head: String,
}

async fn compare_refs(
    State(state): State<AppState>,
    Query(q): Query<CompareParams>,
) -> ApiResult<Json<RefComparison>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(state.git.compare_refs(&rp, &q.base, &q.head).await?))
}

#[derive(Deserialize)]
struct FileHistoryParams {
    repo: String,
    path: String,
    limit: Option<usize>,
}

async fn file_history(
    State(state): State<AppState>,
    Query(q): Query<FileHistoryParams>,
) -> ApiResult<Json<Vec<CommitNode>>> {
    let rp = require_repo(&q.repo)?;
    Ok(Json(
        state
            .git
            .file_history(&rp, &q.path, q.limit.unwrap_or(100))
            .await?,
    ))
}

async fn repo_insights(
    State(state): State<AppState>,
    Query(p): Query<RepoParam>,
) -> ApiResult<Json<RepoInsights>> {
    let rp = require_repo(&p.repo)?;
    Ok(Json(state.git.repo_insights(&rp).await?))
}

#[derive(Deserialize)]
struct PatchParams {
    repo: String,
    rev: String,
    base: Option<String>,
}

async fn export_patch(
    State(state): State<AppState>,
    Query(q): Query<PatchParams>,
) -> ApiResult<Json<Value>> {
    let rp = require_repo(&q.repo)?;
    let patch = state
        .git
        .export_patch(&rp, &q.rev, q.base.as_deref())
        .await?;
    Ok(Json(json!({ "patch": patch })))
}

#[derive(Deserialize)]
struct ExecGitReq {
    repo: String,
    args: Vec<String>,
}

async fn exec_safe_git(
    State(state): State<AppState>,
    Json(req): Json<ExecGitReq>,
) -> ApiResult<Json<GitExecResult>> {
    let rp = require_repo(&req.repo)?;
    let res = state.git.exec_safe_git(&rp, &req.args).await?;
    let _ = state.events.send(LiveEvent::GitCommandLog {
        command: res.command.clone(),
        repo_path: req.repo,
        duration_ms: res.duration_ms,
        success: res.exit_code == 0,
        summary: if res.exit_code == 0 {
            format!("exit 0 ({} chars)", res.stdout.len())
        } else {
            format!("exit {}: {}", res.exit_code, res.stderr.lines().next().unwrap_or(""))
        },
        timestamp: chrono::Utc::now().timestamp(),
    });
    Ok(Json(res))
}
