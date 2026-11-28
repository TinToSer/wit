export interface RemoteInfo {
  name: string;
  fetch_url: string;
  push_url: string;
}

export type RepoState = 'clean' | 'merging' | 'rebasing' | 'cherry_picking' | 'reverting' | 'bisecting';

export interface RepoInfo {
  path: string;
  name: string;
  head_branch: string | null;
  head_sha: string | null;
  is_detached: boolean;
  is_bare: boolean;
  is_partial_clone: boolean;
  partial_filter: string | null;
  remotes: RemoteInfo[];
  ahead: number;
  behind: number;
  state: RepoState;
}

export interface RecentRepo {
  path: string;
  name: string;
  last_opened: number;
  watch_enabled: boolean;
}

export type CloneMode = 'tree_only' | 'full_data';

export interface CloneRequest {
  url: string;
  destination: string;
  mode: CloneMode;
  treeless?: boolean;
  depth?: number | null;
  branch?: string | null;
  recurse_submodules?: boolean;
}

export interface CloneProgress {
  job_id: string;
  stage: string;
  percent: number | null;
  message: string;
  done: boolean;
  success: boolean;
  repo_path: string | null;
  error: string | null;
}

export interface RefBadge {
  name: string;
  kind: 'local_branch' | 'remote_branch' | 'tag' | 'head';
  is_head: boolean;
}

export interface GraphEdge {
  from_lane: number;
  to_lane: number;
  color_idx: number;
  kind: 'pass_through' | 'to_parent' | 'from_child';
}

export interface CommitNode {
  sha: string;
  short_sha: string;
  parents: string[];
  author_name: string;
  author_email: string;
  author_time: number;
  committer_name: string;
  committer_time: number;
  subject: string;
  body: string;
  refs: RefBadge[];
  lane: number;
  color_idx: number;
  edges: GraphEdge[];
  max_lanes: number;
}

export interface CommitGraphPage {
  commits: CommitNode[];
  has_more: boolean;
  max_lanes: number;
}

export type FileChangeKind =
  | 'added'
  | 'modified'
  | 'deleted'
  | 'renamed'
  | 'copied'
  | 'type_changed'
  | 'unmerged'
  | 'untracked';

export interface CommitFileChange {
  path: string;
  old_path: string | null;
  status: FileChangeKind;
  additions: number;
  deletions: number;
  is_binary: boolean;
}

export interface DiffStats {
  additions: number;
  deletions: number;
  files_changed: number;
}

export interface CommitDetail {
  commit: CommitNode;
  files: CommitFileChange[];
  stats: DiffStats;
}

export interface StatusEntry {
  path: string;
  old_path: string | null;
  status: FileChangeKind;
}

export interface RepoStatus {
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  staged: StatusEntry[];
  unstaged: StatusEntry[];
  untracked: StatusEntry[];
  conflicted: StatusEntry[];
}

export interface WordSpan {
  start: number;
  end: number;
  changed: boolean;
}

export interface DiffLine {
  kind: 'context' | 'add' | 'delete';
  old_line: number | null;
  new_line: number | null;
  content: string;
  word_spans?: WordSpan[];
}

export interface DiffHunk {
  index: number;
  old_start: number;
  old_lines: number;
  new_start: number;
  new_lines: number;
  header: string;
  lines: DiffLine[];
}

export interface FileDiff {
  path: string;
  old_path: string | null;
  is_binary: boolean;
  old_size: number;
  new_size: number;
  mime_type: string;
  hunks: DiffHunk[];
  stats: DiffStats;
  old_ref: string;
  new_ref: string;
  truncated: boolean;
}

export interface BranchInfo {
  name: string;
  full_name: string;
  is_remote: boolean;
  is_head: boolean;
  upstream: string | null;
  target_sha: string;
  ahead: number;
  behind: number;
  last_commit_time: number;
  last_commit_subject: string;
}

export interface TagInfo {
  name: string;
  target_sha: string;
  message: string;
  tagger: string;
  date: number;
  is_annotated: boolean;
}

export interface StashEntry {
  index: number;
  ref_name: string;
  message: string;
  sha: string;
  time: number;
}

export interface WorktreeInfo {
  path: string;
  head_sha: string;
  branch: string | null;
  is_main: boolean;
  is_bare: boolean;
  is_locked: boolean;
  is_prunable: boolean;
}

export interface SubmoduleInfo {
  path: string;
  sha: string;
  status: string;
  describe: string;
}

export interface ReflogEntry {
  selector: string;
  sha: string;
  short_sha: string;
  action: string;
  message: string;
  time: number;
}

export interface BlameLine {
  line_no: number;
  sha: string;
  short_sha: string;
  author: string;
  time: number;
  summary: string;
  content: string;
}

export interface TreeEntry {
  name: string;
  path: string;
  kind: 'blob' | 'tree' | 'commit';
  sha: string;
  size: number | null;
}

export interface ConflictFile {
  path: string;
  base: string;
  ours: string;
  theirs: string;
  working: string;
}

export interface BisectState {
  active: boolean;
  current_sha: string | null;
  log: string[];
}

export interface SearchHit {
  kind: 'code' | 'commit';
  path: string | null;
  line_no: number | null;
  sha: string | null;
  preview: string;
}

// ---- Comparator Plugins ----

export type PluginKind = 'builtin' | 'web' | 'wasm' | 'cli';

export interface PluginMatchers {
  extensions: string[];
  globs: string[];
  mime_prefixes: string[];
  magic_hex: string[];
  match_all: boolean;
}

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  kind: PluginKind;
  entry: string;
  args: string[];
  priority: number;
  modes: string[];
  matchers: PluginMatchers;
  enabled: boolean;
  builtin: boolean;
}

export interface MatchedPlugin {
  id: string;
  name: string;
  kind: PluginKind;
  priority: number;
  score: number;
  reason: string;
  modes: string[];
  web_entry_url: string | null;
}

export type ComparatorOutput =
  | {
      format: 'semantic_tree';
      summary: string;
      entries: Array<{
        path: string;
        kind: 'added' | 'removed' | 'modified' | 'type_changed';
        left_value: unknown;
        right_value: unknown;
      }>;
    }
  | {
      format: 'hex';
      left_size: number;
      right_size: number;
      diff_byte_count: number;
      rows: Array<{
        offset: number;
        left_hex: Array<number | null>;
        right_hex: Array<number | null>;
        changed_indices: number[];
      }>;
      truncated: boolean;
    }
  | {
      format: 'table';
      headers: string[];
      rows: Array<{
        row_index: number;
        kind: string;
        left_cells: string[];
        right_cells: string[];
        changed_cols: number[];
      }>;
    }
  | { format: 'html'; summary: string; html: string }
  | { format: 'structured_json'; summary: string; data: unknown };

// ---- Automation & AI ----

export interface AutomationConfig {
  enabled: boolean;
  fetch_interval_secs: number;
  max_concurrent_jobs: number;
  watch_fs: boolean;
}

export type TriggerKind =
  | 'remote_fetch'
  | 'local_commit'
  | 'branch_change'
  | 'file_change'
  | 'schedule'
  | 'manual_macro';

export type AiProvider = 'open_ai_compatible' | 'anthropic' | 'gemini' | 'ollama' | 'cli_agent';

export interface RuleConditions {
  branch_globs: string[];
  file_globs: string[];
  commit_message_regex: string | null;
  author_regex: string | null;
  diff_pattern_regex: string | null;
  schedule_interval_secs: number | null;
}

export type WorkflowAction =
  | {
      type: 'run_program';
      command: string;
      args: string[];
      cwd?: string | null;
      env?: Record<string, string>;
      timeout_secs?: number;
    }
  | {
      type: 'ai_agent';
      name: string;
      provider: AiProvider;
      model: string;
      endpoint?: string | null;
      api_key_env?: string | null;
      api_key?: string | null;
      cli_command?: string | null;
      cli_args?: string[];
      prompt_template: string;
      save_as_annotation?: boolean;
      include_diff?: boolean;
      max_diff_chars?: number;
    }
  | {
      type: 'send_email';
      smtp_host: string;
      smtp_port: number;
      username?: string | null;
      password_env?: string | null;
      from: string;
      to: string[];
      subject_template: string;
      body_template: string;
    }
  | {
      type: 'webhook';
      url: string;
      method: string;
      headers?: Record<string, string>;
      body_template: string;
    }
  | {
      type: 'notify';
      title_template: string;
      body_template: string;
      severity: string;
    }
  | {
      type: 'git_action';
      args: string[];
    };

export interface WorkflowRule {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
  repo_path: string | null;
  trigger: TriggerKind;
  conditions: RuleConditions;
  actions: WorkflowAction[];
  shortcut: string | null;
  created_at: number;
  updated_at: number;
}

export interface ActionExecutionLog {
  action_index: number;
  action_type: string;
  status: string;
  command_preview: string;
  stdout: string;
  stderr: string;
  duration_ms: number;
}

export interface RuleRunRecord {
  id: string;
  rule_id: string;
  rule_name: string;
  repo_path: string;
  trigger: TriggerKind;
  commit_sha: string | null;
  branch: string;
  status: string;
  dry_run: boolean;
  started_at: number;
  finished_at: number | null;
  duration_ms: number;
  logs: ActionExecutionLog[];
}

export interface AiAnnotation {
  id: string;
  repo_path: string;
  commit_sha: string;
  file_path: string | null;
  line: number | null;
  agent_name: string;
  severity: 'info' | 'warning' | 'critical' | 'approved' | string;
  summary: string;
  content_markdown: string;
  created_at: number;
}

export interface DryRunResult {
  rule_id: string;
  rule_name: string;
  condition_report: {
    matched: boolean;
    reasons: string[];
    matched_diff_lines: string[];
  };
  resolved_placeholders: Record<string, string>;
  planned_actions: ActionExecutionLog[];
  executed_run: RuleRunRecord | null;
}

export interface SystemStats {
  rss_mb: number;
  cpu_percent: number;
  automation_enabled: boolean;
  watched_repos: number;
  uptime_secs: number;
}

export interface RefComparison {
  base: string;
  head: string;
  ahead_commits: CommitNode[];
  behind_commits: CommitNode[];
  files: CommitFileChange[];
  stats: DiffStats;
}

export interface DayActivity {
  date: string;
  count: number;
}

export interface ContributorStat {
  name: string;
  email: string;
  commits: number;
  last_commit_time: number;
  first_commit_time: number;
}

export interface FileChurn {
  path: string;
  touches: number;
}

export interface LanguageStat {
  language: string;
  files: number;
  percent: number;
}

export interface RepoInsights {
  total_commits: number;
  total_contributors: number;
  total_files: number;
  heatmap: DayActivity[];
  weekday_counts: number[];
  hour_counts: number[];
  contributors: ContributorStat[];
  file_churn: FileChurn[];
  languages: LanguageStat[];
}

export interface GitExecResult {
  command: string;
  stdout: string;
  stderr: string;
  exit_code: number;
  duration_ms: number;
}

export interface GitCommandLogEvent {
  command: string;
  repo_path: string;
  duration_ms: number;
  success: boolean;
  summary: string;
  timestamp: number;
}

export type LiveEvent =
  | { event: 'repo_changed'; repo_path: string; reason: string }
  | ({ event: 'clone_progress' } & CloneProgress)
  | ({ event: 'automation_run_updated' } & RuleRunRecord)
  | ({ event: 'ai_annotation_created' } & AiAnnotation)
  | { event: 'notification'; title: string; body: string; severity: string; repo_path: string }
  | ({ event: 'system_stats' } & SystemStats)
  | ({ event: 'git_command_log' } & GitCommandLogEvent);
