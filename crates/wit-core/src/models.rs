use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoInfo {
    pub path: String,
    pub name: String,
    pub head_branch: Option<String>,
    pub head_sha: Option<String>,
    pub is_detached: bool,
    pub is_bare: bool,
    pub is_partial_clone: bool,
    pub partial_filter: Option<String>,
    pub remotes: Vec<RemoteInfo>,
    pub ahead: usize,
    pub behind: usize,
    pub state: RepoState,
    pub total_commits_hint: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RepoState {
    Clean,
    Merging,
    Rebasing,
    CherryPicking,
    Reverting,
    Bisecting,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CloneMode {
    /// Downloads full commit history and directory/tree metadata immediately; blobs fetched on demand (`--filter=blob:none`, or `--filter=tree:0` if `treeless` is set)
    TreeOnly,
    /// Downloads complete repository history, trees, and file contents locally
    FullData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneRequest {
    pub url: String,
    pub destination: String,
    pub mode: CloneMode,
    #[serde(default)]
    pub treeless: bool,
    pub depth: Option<u32>,
    pub branch: Option<String>,
    #[serde(default)]
    pub recurse_submodules: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneProgress {
    pub job_id: String,
    pub stage: String,
    pub percent: Option<u8>,
    pub message: String,
    pub done: bool,
    pub success: bool,
    pub repo_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefBadge {
    pub name: String,
    pub kind: RefKind,
    pub is_head: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    LocalBranch,
    RemoteBranch,
    Tag,
    Head,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from_lane: usize,
    pub to_lane: usize,
    pub color_idx: usize,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    PassThrough,
    ToParent,
    FromChild,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitNode {
    pub sha: String,
    pub short_sha: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub author_time: i64,
    pub committer_name: String,
    pub committer_time: i64,
    pub subject: String,
    pub body: String,
    pub refs: Vec<RefBadge>,
    pub lane: usize,
    pub color_idx: usize,
    pub edges: Vec<GraphEdge>,
    pub max_lanes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CommitQuery {
    pub limit: Option<usize>,
    pub skip: Option<usize>,
    pub branch: Option<String>,
    pub search: Option<String>,
    pub author: Option<String>,
    pub path: Option<String>,
    pub diff_regex: Option<String>,
    pub all_refs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitGraphPage {
    pub commits: Vec<CommitNode>,
    pub has_more: bool,
    pub max_lanes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitDetail {
    pub commit: CommitNode,
    pub files: Vec<CommitFileChange>,
    pub stats: DiffStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitFileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileChangeKind,
    pub additions: usize,
    pub deletions: usize,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Unmerged,
    Untracked,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RepoStatus {
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub staged: Vec<StatusEntry>,
    pub unstaged: Vec<StatusEntry>,
    pub untracked: Vec<StatusEntry>,
    pub conflicted: Vec<StatusEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileChangeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiffStats {
    pub additions: usize,
    pub deletions: usize,
    pub files_changed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordSpan {
    pub start: usize,
    pub end: usize,
    pub changed: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    Context,
    Add,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_spans: Vec<WordSpan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffHunk {
    pub index: usize,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub is_binary: bool,
    pub old_size: usize,
    pub new_size: usize,
    pub mime_type: String,
    pub hunks: Vec<DiffHunk>,
    pub stats: DiffStats,
    pub old_ref: String,
    pub new_ref: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub full_name: String,
    pub is_remote: bool,
    pub is_head: bool,
    pub upstream: Option<String>,
    pub target_sha: String,
    pub ahead: usize,
    pub behind: usize,
    pub last_commit_time: i64,
    pub last_commit_subject: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagInfo {
    pub name: String,
    pub target_sha: String,
    pub message: String,
    pub tagger: String,
    pub date: i64,
    pub is_annotated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashEntry {
    pub index: usize,
    pub ref_name: String,
    pub message: String,
    pub sha: String,
    pub time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: String,
    pub head_sha: String,
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_bare: bool,
    pub is_locked: bool,
    pub is_prunable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmoduleInfo {
    pub path: String,
    pub sha: String,
    pub status: String,
    pub describe: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReflogEntry {
    pub selector: String,
    pub sha: String,
    pub short_sha: String,
    pub action: String,
    pub message: String,
    pub time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLine {
    pub line_no: u32,
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub time: i64,
    pub summary: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeEntry {
    pub name: String,
    pub path: String,
    pub kind: String, // "blob" | "tree" | "commit"
    pub sha: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub base: String,
    pub ours: String,
    pub theirs: String,
    pub working: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveRebaseItem {
    pub action: String, // pick, reword, edit, squash, fixup, drop
    pub sha: String,
    pub subject: String,
    pub new_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectState {
    pub active: bool,
    pub current_sha: Option<String>,
    pub log: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: String, // "code" | "commit"
    pub path: Option<String>,
    pub line_no: Option<u32>,
    pub sha: Option<String>,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlobPayload {
    pub path: String,
    pub rev: String,
    pub mime_type: String,
    pub is_binary: bool,
    pub size: usize,
    pub magic_hex: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefComparison {
    pub base: String,
    pub head: String,
    pub ahead_commits: Vec<CommitNode>,
    pub behind_commits: Vec<CommitNode>,
    pub files: Vec<CommitFileChange>,
    pub stats: DiffStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayActivity {
    pub date: String, // YYYY-MM-DD
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributorStat {
    pub name: String,
    pub email: String,
    pub commits: usize,
    pub last_commit_time: i64,
    pub first_commit_time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChurn {
    pub path: String,
    pub touches: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageStat {
    pub language: String,
    pub files: usize,
    pub percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoInsights {
    pub total_commits: usize,
    pub total_contributors: usize,
    pub total_files: usize,
    pub heatmap: Vec<DayActivity>,
    pub weekday_counts: [usize; 7], // Sun..Sat
    pub hour_counts: [usize; 24],
    pub contributors: Vec<ContributorStat>,
    pub file_churn: Vec<FileChurn>,
    pub languages: Vec<LanguageStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitExecResult {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub duration_ms: u64,
}
