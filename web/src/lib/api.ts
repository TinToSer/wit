import type {
  AiAnnotation,
  AiProvider,
  AutomationConfig,
  BisectState,
  BlameLine,
  BranchInfo,
  CloneRequest,
  CommitDetail,
  CommitGraphPage,
  ComparatorOutput,
  ConflictFile,
  DryRunResult,
  FileDiff,
  GitExecResult,
  LiveEvent,
  MatchedPlugin,
  PluginKind,
  PluginManifest,
  RecentRepo,
  RefComparison,
  ReflogEntry,
  RemoteInfo,
  RepoInfo,
  RepoInsights,
  RepoStatus,
  RuleRunRecord,
  SearchHit,
  StashEntry,
  SubmoduleInfo,
  TagInfo,
  TreeEntry,
  WorkflowRule,
  WorktreeInfo,
} from './types';

async function request<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
    ...init,
  });
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const data = await res.json();
      if (data?.error) msg = data.error;
    } catch {
      msg = await res.text();
    }
    throw new Error(msg);
  }
  return res.json() as Promise<T>;
}

const qs = (params: Record<string, string | number | boolean | null | undefined>) => {
  const u = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '') u.set(k, String(v));
  }
  return u.toString();
};

export const api = {
  // Filesystem Browser & Native OS Picker
  fsList: (path = '', include_files = false) =>
    request<{
      current_path: string;
      parent_path: string | null;
      drives: string[];
      shortcuts: Array<{ name: string; path: string }>;
      entries: Array<{ name: string; path: string; is_dir: boolean; is_git_repo: boolean; size: number | null }>;
    }>(`/api/fs/list?${qs({ path, include_files })}`),
  fsMkdir: (parent: string, name: string) =>
    request<{ path: string }>('/api/fs/mkdir', { method: 'POST', body: JSON.stringify({ parent, name }) }),
  fsPickNative: (mode: 'dir' | 'file', initial_dir?: string, title?: string) =>
    request<{ path: string | null }>('/api/fs/pick-native', {
      method: 'POST',
      body: JSON.stringify({ mode, initial_dir: initial_dir || null, title: title || null }),
    }),

  // Repos
  recentRepos: () => request<{ default_repo: string | null; repos: RecentRepo[] }>('/api/repos/recent'),
  openRepo: (path: string) => request<RepoInfo>('/api/repos/open', { method: 'POST', body: JSON.stringify({ path }) }),
  initRepo: (path: string, default_branch = 'main') =>
    request<RepoInfo>('/api/repos/init', { method: 'POST', body: JSON.stringify({ path, default_branch }) }),
  cloneRepo: (req: CloneRequest) =>
    request<{ job_id: string }>('/api/repos/clone', { method: 'POST', body: JSON.stringify(req) }),

  // Git Reads
  repoInfo: (repo: string) => request<RepoInfo>(`/api/git/info?${qs({ repo })}`),
  commitGraph: (params: {
    repo: string;
    limit?: number;
    skip?: number;
    branch?: string;
    search?: string;
    author?: string;
    path?: string;
    diff_regex?: string;
    all_refs?: boolean;
  }) => request<CommitGraphPage>(`/api/git/graph?${qs(params)}`),
  commitDetail: (repo: string, sha: string) => request<CommitDetail>(`/api/git/commit?${qs({ repo, sha })}`),
  status: (repo: string) => request<RepoStatus>(`/api/git/status?${qs({ repo })}`),
  fileDiff: (params: {
    repo: string;
    path: string;
    old_path?: string | null;
    old_ref: string;
    new_ref: string;
    context?: number;
  }) => request<FileDiff>(`/api/git/diff?${qs(params)}`),
  blobUrl: (repo: string, rev: string, path: string) => `/api/git/blob?${qs({ repo, rev, path })}`,
  blobMeta: (repo: string, rev: string, path: string) =>
    request<{
      path: string;
      rev: string;
      mime_type: string;
      is_binary: boolean;
      size: number;
      magic_hex: string;
      text: string | null;
    }>(`/api/git/blob-meta?${qs({ repo, rev, path })}`),
  listTree: (repo: string, rev = 'HEAD', subpath = '') =>
    request<TreeEntry[]>(`/api/git/tree?${qs({ repo, rev, subpath })}`),
  branches: (repo: string) => request<BranchInfo[]>(`/api/git/branches?${qs({ repo })}`),
  tags: (repo: string) => request<TagInfo[]>(`/api/git/tags?${qs({ repo })}`),
  remotes: (repo: string) => request<RemoteInfo[]>(`/api/git/remotes?${qs({ repo })}`),
  stashes: (repo: string) => request<StashEntry[]>(`/api/git/stashes?${qs({ repo })}`),
  worktrees: (repo: string) => request<WorktreeInfo[]>(`/api/git/worktrees?${qs({ repo })}`),
  submodules: (repo: string) => request<SubmoduleInfo[]>(`/api/git/submodules?${qs({ repo })}`),
  reflog: (repo: string, limit = 100) => request<ReflogEntry[]>(`/api/git/reflog?${qs({ repo, limit })}`),
  blame: (repo: string, path: string, rev?: string) => request<BlameLine[]>(`/api/git/blame?${qs({ repo, path, rev })}`),
  conflictFile: (repo: string, path: string) => request<ConflictFile>(`/api/git/conflict?${qs({ repo, path })}`),
  bisectStatus: (repo: string) => request<BisectState>(`/api/git/bisect?${qs({ repo })}`),
  searchRepo: (repo: string, q: string) => request<SearchHit[]>(`/api/git/search?${qs({ repo, q })}`),
  compareRefs: (repo: string, base: string, head: string) =>
    request<RefComparison>(`/api/git/compare?${qs({ repo, base, head })}`),
  fileHistory: (repo: string, path: string, limit = 100) =>
    request<import('./types').CommitNode[]>(`/api/git/file-history?${qs({ repo, path, limit })}`),
  repoInsights: (repo: string) => request<RepoInsights>(`/api/git/insights?${qs({ repo })}`),
  exportPatch: (repo: string, rev: string, base?: string) =>
    request<{ patch: string }>(`/api/git/patch?${qs({ repo, rev, base })}`),
  execSafeGit: (repo: string, args: string[]) =>
    request<GitExecResult>('/api/git/exec', { method: 'POST', body: JSON.stringify({ repo, args }) }),

  // Git Writes
  stage: (repo: string, paths: string[] = []) =>
    request('/api/git/stage', { method: 'POST', body: JSON.stringify({ repo, paths }) }),
  unstage: (repo: string, paths: string[] = []) =>
    request('/api/git/unstage', { method: 'POST', body: JSON.stringify({ repo, paths }) }),
  discard: (repo: string, paths: string[], include_untracked = true) =>
    request('/api/git/discard', { method: 'POST', body: JSON.stringify({ repo, paths, include_untracked }) }),
  stageHunk: (repo: string, path: string, hunk_index: number, stage: boolean, selected_lines?: number[]) =>
    request('/api/git/stage-hunk', {
      method: 'POST',
      body: JSON.stringify({ repo, path, hunk_index, stage, selected_lines: selected_lines ?? null }),
    }),
  commit: (repo: string, message: string, amend = false, sign = false) =>
    request<{ ok: boolean; sha: string }>('/api/git/commit', {
      method: 'POST',
      body: JSON.stringify({ repo, message, amend, sign }),
    }),
  createBranch: (repo: string, name: string, start_point?: string, checkout = true) =>
    request('/api/git/branches/create', {
      method: 'POST',
      body: JSON.stringify({ repo, name, start_point: start_point || null, checkout }),
    }),
  checkout: (repo: string, target: string) =>
    request('/api/git/branches/checkout', { method: 'POST', body: JSON.stringify({ repo, target }) }),
  deleteBranch: (repo: string, name: string, force = false) =>
    request('/api/git/branches/delete', { method: 'POST', body: JSON.stringify({ repo, name, force }) }),
  createTag: (repo: string, name: string, target?: string, message?: string) =>
    request('/api/git/tags/create', {
      method: 'POST',
      body: JSON.stringify({ repo, name, target: target || null, message: message || null }),
    }),
  deleteTag: (repo: string, name: string) =>
    request('/api/git/tags/delete', { method: 'POST', body: JSON.stringify({ repo, name }) }),
  fetch: (repo: string, prune = false) =>
    request('/api/git/fetch', { method: 'POST', body: JSON.stringify({ repo, prune }) }),
  pull: (repo: string, rebase = false) =>
    request('/api/git/pull', { method: 'POST', body: JSON.stringify({ repo, rebase }) }),
  push: (repo: string, opts: { force_with_lease?: boolean; set_upstream?: boolean; tags?: boolean } = {}) =>
    request('/api/git/push', { method: 'POST', body: JSON.stringify({ repo, ...opts }) }),
  merge: (repo: string, branch: string, mode = '') =>
    request('/api/git/merge', { method: 'POST', body: JSON.stringify({ repo, branch, mode }) }),
  mergeAbort: (repo: string) =>
    request('/api/git/merge/abort', { method: 'POST', body: JSON.stringify({ repo }) }),
  cherryPick: (repo: string, target: string) =>
    request('/api/git/cherry-pick', { method: 'POST', body: JSON.stringify({ repo, target }) }),
  revert: (repo: string, target: string) =>
    request('/api/git/revert', { method: 'POST', body: JSON.stringify({ repo, target }) }),
  reset: (repo: string, target: string, mode: 'soft' | 'mixed' | 'hard') =>
    request('/api/git/reset', { method: 'POST', body: JSON.stringify({ repo, target, mode }) }),
  resolveConflict: (repo: string, path: string, content: string, stage_after = true) =>
    request('/api/git/conflict/resolve', { method: 'POST', body: JSON.stringify({ repo, path, content, stage_after }) }),
  interactiveRebase: (repo: string, onto_sha: string, items: Array<{ action: string; sha: string; subject: string }>) =>
    request('/api/git/rebase/interactive', { method: 'POST', body: JSON.stringify({ repo, onto_sha, items }) }),
  rebaseAction: (repo: string, action: 'continue' | 'abort' | 'skip') =>
    request('/api/git/rebase/action', { method: 'POST', body: JSON.stringify({ repo, action }) }),
  stashPush: (repo: string, message?: string, include_untracked = true) =>
    request('/api/git/stashes/push', {
      method: 'POST',
      body: JSON.stringify({ repo, message: message || null, include_untracked }),
    }),
  stashAction: (repo: string, action: 'apply' | 'pop' | 'drop', index: number) =>
    request('/api/git/stashes/action', { method: 'POST', body: JSON.stringify({ repo, action, index }) }),
  worktreeAdd: (repo: string, dest: string, branch?: string, new_branch?: string) =>
    request('/api/git/worktrees/add', { method: 'POST', body: JSON.stringify({ repo, dest, branch, new_branch }) }),
  worktreeRemove: (repo: string, path: string, force = false) =>
    request('/api/git/worktrees/remove', { method: 'POST', body: JSON.stringify({ repo, path, force }) }),
  submoduleUpdate: (repo: string) =>
    request('/api/git/submodules/update', { method: 'POST', body: JSON.stringify({ repo }) }),
  bisectStart: (repo: string, bad: string, good: string) =>
    request('/api/git/bisect/start', { method: 'POST', body: JSON.stringify({ repo, bad, good }) }),
  bisectMark: (repo: string, verdict: 'good' | 'bad' | 'skip' | 'reset') =>
    request('/api/git/bisect/mark', { method: 'POST', body: JSON.stringify({ repo, verdict }) }),

  // Plugins
  listPlugins: () => request<PluginManifest[]>('/api/plugins'),
  reloadPlugins: () => request<PluginManifest[]>('/api/plugins/reload', { method: 'POST' }),
  togglePlugin: (id: string, enabled: boolean) =>
    request<PluginManifest>('/api/plugins/toggle', { method: 'POST', body: JSON.stringify({ id, enabled }) }),
  matchPlugins: (path: string, mime_type = '', magic_hex = '') =>
    request<MatchedPlugin[]>(`/api/plugins/match?${qs({ path, mime_type, magic_hex })}`),
  compareWithPlugin: (req: {
    repo: string;
    plugin_id: string;
    path: string;
    old_path?: string | null;
    old_ref: string;
    new_ref: string;
  }) => request<ComparatorOutput>('/api/plugins/compare', { method: 'POST', body: JSON.stringify(req) }),
  createPlugin: (req: {
    id: string;
    name: string;
    description: string;
    kind: PluginKind;
    extensions: string[];
    globs: string[];
    priority?: number;
    entry_content_or_cmd: string;
    args?: string[];
  }) => request<PluginManifest>('/api/plugins', { method: 'POST', body: JSON.stringify(req) }),

  // Automation & AI
  automationConfig: () => request<AutomationConfig>('/api/automation/config'),
  saveAutomationConfig: (cfg: AutomationConfig) =>
    request<AutomationConfig>('/api/automation/config', { method: 'POST', body: JSON.stringify(cfg) }),
  placeholders: () => request<Array<{ token: string; description: string }>>('/api/automation/placeholders'),
  presets: () => request<WorkflowRule[]>('/api/automation/presets'),
  rules: () => request<WorkflowRule[]>('/api/automation/rules'),
  saveRule: (rule: WorkflowRule) =>
    request<WorkflowRule>('/api/automation/rules', { method: 'POST', body: JSON.stringify(rule) }),
  deleteRule: (id: string) => request(`/api/automation/rules/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  runRule: (id: string, repo: string, commit_sha?: string, dry_run = false, force = false) =>
    request<DryRunResult>(`/api/automation/rules/${encodeURIComponent(id)}/run`, {
      method: 'POST',
      body: JSON.stringify({ repo, commit_sha: commit_sha || null, dry_run, force }),
    }),
  runs: (limit = 50) => request<RuleRunRecord[]>(`/api/automation/runs?limit=${limit}`),
  annotations: (repo?: string, commit_sha?: string) =>
    request<AiAnnotation[]>(`/api/automation/annotations?${qs({ repo, commit_sha })}`),
  deleteAnnotation: (id: string) =>
    request(`/api/automation/annotations/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  quickAiReview: (req: {
    repo: string;
    commit_sha: string;
    provider: AiProvider;
    model: string;
    endpoint?: string;
    api_key?: string;
    api_key_env?: string;
    cli_command?: string;
    cli_args?: string[];
    prompt?: string;
  }) => request<AiAnnotation>('/api/automation/ai/quick-review', { method: 'POST', body: JSON.stringify(req) }),
  generateCommitMessage: (req: {
    repo: string;
    mode?: 'smart_local' | 'ai';
    provider?: AiProvider;
    model?: string;
    endpoint?: string;
    api_key?: string;
    api_key_env?: string;
    cli_command?: string;
  }) =>
    request<{ message: string; source: string }>('/api/automation/ai/commit-message', {
      method: 'POST',
      body: JSON.stringify(req),
    }),
};

export function connectLiveEvents(onEvent: (evt: LiveEvent) => void): () => void {
  let ws: WebSocket | null = null;
  let closed = false;
  let retryTimer: ReturnType<typeof setTimeout> | null = null;

  const connect = () => {
    if (closed) return;
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    ws = new WebSocket(`${proto}//${location.host}/api/ws`);
    ws.onmessage = (ev) => {
      try {
        onEvent(JSON.parse(ev.data) as LiveEvent);
      } catch {
        // ignore malformed frames
      }
    };
    ws.onclose = () => {
      if (!closed) {
        retryTimer = setTimeout(connect, 2000);
      }
    };
  };

  connect();
  return () => {
    closed = true;
    if (retryTimer) clearTimeout(retryTimer);
    ws?.close();
  };
}
