<script lang="ts">
  import { fly, fade } from 'svelte/transition';
  import {
    GitBranch,
    GitCommitHorizontal,
    FileDiff,
    Wrench,
    GitCompareArrows,
    Activity,
    Puzzle,
    Zap,
    GitFork,
    FolderOpen,
    RefreshCw,
    ArrowDownToLine,
    ArrowUpFromLine,
    Sun,
    Moon,
    Command,
    Cpu,
    MemoryStick,
    AlertTriangle,
    FolderTree,
    Terminal,
    Plus,
    X,
  } from 'lucide-svelte';
  import { api, connectLiveEvents } from './lib/api';
  import CloneModal from './lib/components/CloneModal.svelte';
  import OpenRepoModal from './lib/components/OpenRepoModal.svelte';
  import CommitGraph from './lib/components/CommitGraph.svelte';
  import ChangesView from './lib/components/ChangesView.svelte';
  import BranchesToolsView from './lib/components/BranchesToolsView.svelte';
  import CompareView from './lib/components/CompareView.svelte';
  import InsightsView from './lib/components/InsightsView.svelte';
  import PluginsView from './lib/components/PluginsView.svelte';
  import AutomationView from './lib/components/AutomationView.svelte';
  import RebaseModal from './lib/components/RebaseModal.svelte';
  import FileHistoryModal from './lib/components/FileHistoryModal.svelte';
  import ConsoleDrawer from './lib/components/ConsoleDrawer.svelte';
  import CommandPalette, { type PaletteItem } from './lib/components/CommandPalette.svelte';
  import type {
    AiAnnotation,
    AutomationConfig,
    BranchInfo,
    CloneProgress,
    CommitNode,
    GitCommandLogEvent,
    RecentRepo,
    RepoInfo,
    RepoStatus,
    RuleRunRecord,
    SystemStats,
  } from './lib/types';

  type ActiveTab = 'graph' | 'changes' | 'tools' | 'compare' | 'insights' | 'plugins' | 'automation';

  interface RepoTab {
    path: string;
    name: string;
  }

  let activeTab = $state<ActiveTab>('graph');
  let darkMode = $state(true);

  let openTabs = $state<RepoTab[]>([]);
  let currentRepo = $state('');
  let repoInfo = $state<RepoInfo | null>(null);
  let repoStatus = $state<RepoStatus | null>(null);
  let branches = $state<BranchInfo[]>([]);
  let recentRepos = $state<RecentRepo[]>([]);
  let refreshSeq = $state(0);

  let cloneOpen = $state(false);
  let openRepoModal = $state(false);
  let activeCloneJobId = $state<string | null>(null);
  let cloneProgress = $state<CloneProgress | null>(null);

  let paletteOpen = $state(false);
  let consoleOpen = $state(false);
  let gitLiveLogs = $state<GitCommandLogEvent[]>([]);
  let fileHistoryPath = $state<string | null>(null);
  let compareRefsState = $state<{ base: string; head: string }>({ base: 'HEAD~1', head: 'HEAD' });

  let rebaseState = $state<{ open: boolean; ontoSha: string; commits: CommitNode[] }>({
    open: false,
    ontoSha: '',
    commits: [],
  });

  let autoConfig = $state<AutomationConfig>({
    enabled: false,
    fetch_interval_secs: 60,
    max_concurrent_jobs: 2,
    watch_fs: true,
  });
  let runs = $state<RuleRunRecord[]>([]);
  let annotations = $state<AiAnnotation[]>([]);
  let stats = $state<SystemStats>({
    rss_mb: 0,
    cpu_percent: 0,
    automation_enabled: false,
    watched_repos: 0,
    uptime_secs: 0,
  });

  let syncing = $state(false);
  let toasts = $state<Array<{ id: number; msg: string; tone: 'info' | 'ok' | 'err' }>>([]);
  let nextToastId = 1;

  let dirtyCount = $derived(
    (repoStatus?.staged.length ?? 0) +
      (repoStatus?.unstaged.length ?? 0) +
      (repoStatus?.untracked.length ?? 0) +
      (repoStatus?.conflicted.length ?? 0)
  );

  function repoDisplayName(path: string): string {
    const clean = path.replace(/[\\/]+$/, '');
    const parts = clean.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

  function persistTabs(tabs: RepoTab[]) {
    try {
      localStorage.setItem('wit.openRepos', JSON.stringify(tabs));
    } catch {}
  }

  function ensureRepoTab(path: string, name?: string) {
    if (!path) return;
    const norm = path.toLowerCase();
    const existing = openTabs.find((t) => t.path.toLowerCase() === norm);
    if (existing) {
      if (name && existing.name !== name) {
        openTabs = openTabs.map((t) => (t.path.toLowerCase() === norm ? { ...t, name } : t));
        persistTabs(openTabs);
      }
      return;
    }
    openTabs = [...openTabs, { path, name: name || repoDisplayName(path) }];
    persistTabs(openTabs);
  }

  function closeRepoTab(path: string) {
    const norm = path.toLowerCase();
    const idx = openTabs.findIndex((t) => t.path.toLowerCase() === norm);
    if (idx < 0) return;
    const next = openTabs.filter((t) => t.path.toLowerCase() !== norm);
    openTabs = next;
    persistTabs(next);

    if (currentRepo.toLowerCase() === norm) {
      const fallback = next[Math.min(idx, next.length - 1)];
      if (fallback) {
        openRepoPath(fallback.path, true);
      } else {
        currentRepo = '';
        repoInfo = null;
        repoStatus = null;
        branches = [];
        annotations = [];
      }
    }
  }

  function pushToast(msg: string, tone: 'info' | 'ok' | 'err' = 'info') {
    const id = nextToastId++;
    toasts = [...toasts.slice(-3), { id, msg, tone }];
    setTimeout(() => {
      toasts = toasts.filter((t) => t.id !== id);
    }, 3800);
  }

  function toggleTheme() {
    darkMode = !darkMode;
    document.documentElement.classList.toggle('dark', darkMode);
    try { localStorage.setItem('wit.theme', darkMode ? 'dark' : 'light'); } catch {}
  }

  async function refreshRepo() {
    if (!currentRepo) return;
    try {
      const [info, st, br, anns] = await Promise.all([
        api.repoInfo(currentRepo),
        api.status(currentRepo),
        api.branches(currentRepo),
        api.annotations(currentRepo),
      ]);
      repoInfo = info;
      repoStatus = st;
      branches = br;
      annotations = anns;
      ensureRepoTab(info.path, info.name);
      refreshSeq++;
    } catch (e: unknown) {
      pushToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function openRepoPath(path: string, silent = false) {
    if (!path.trim()) return;
    try {
      const info = await api.openRepo(path.trim());
      currentRepo = info.path;
      repoInfo = info;
      ensureRepoTab(info.path, info.name);
      const rec = await api.recentRepos();
      recentRepos = rec.repos;
      await refreshRepo();
      if (!silent) pushToast(`Opened ${info.name}`, 'ok');
    } catch (e: unknown) {
      pushToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  function promptOpenLocal() {
    openRepoModal = true;
  }

  function openCompareRefs(base: string, head: string) {
    compareRefsState = { base, head };
    activeTab = 'compare';
  }

  async function doSync(kind: 'fetch' | 'pull' | 'push') {
    if (!currentRepo) return;
    syncing = true;
    try {
      if (kind === 'fetch') await api.fetch(currentRepo, true);
      else if (kind === 'pull') await api.pull(currentRepo, false);
      else await api.push(currentRepo);
      pushToast(`${kind.toUpperCase()} completed`, 'ok');
      await refreshRepo();
    } catch (e: unknown) {
      pushToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      syncing = false;
    }
  }

  async function toggleAutomationMaster() {
    try {
      const saved = await api.saveAutomationConfig({ ...autoConfig, enabled: !autoConfig.enabled });
      autoConfig = saved;
      pushToast(`Automation Mode ${saved.enabled ? 'ENABLED' : 'paused'}`, saved.enabled ? 'ok' : 'info');
    } catch (e: unknown) {
      pushToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  let paletteItems: PaletteItem[] = $derived([
    { id: 'clone', label: 'Clone Repository (Tree-Info-Only / Full Toggle)', hint: 'Modal', action: () => (cloneOpen = true) },
    { id: 'open', label: 'Open or Initialize Local Repository', hint: 'Path', action: promptOpenLocal },
    { id: 'fetch', label: 'Git Fetch All (--prune)', hint: 'Remote', action: () => doSync('fetch') },
    { id: 'pull', label: 'Git Pull', hint: 'Remote', action: () => doSync('pull') },
    { id: 'push', label: 'Git Push', hint: 'Remote', action: () => doSync('push') },
    { id: 'auto', label: `${autoConfig.enabled ? 'Pause' : 'Enable'} Automation Mode`, hint: 'Daemon', action: toggleAutomationMaster },
    { id: 'console', label: `${consoleOpen ? 'Close' : 'Open'} Safe Git Console Drawer`, hint: 'Ctrl+`', action: () => (consoleOpen = !consoleOpen) },
    { id: 'tab-graph', label: 'Go to Commit Graph & History', hint: '1', action: () => (activeTab = 'graph') },
    { id: 'tab-changes', label: 'Go to Working Tree & Staging', hint: '2', action: () => (activeTab = 'changes') },
    { id: 'tab-tools', label: 'Go to Branches, Reflog, Tree, Blame & Bisect', hint: '3', action: () => (activeTab = 'tools') },
    { id: 'tab-compare', label: 'Go to Compare Any Two Refs & Patch Export', hint: '4', action: () => (activeTab = 'compare') },
    { id: 'tab-insights', label: 'Go to Repository Insights & Pulse Analytics', hint: '5', action: () => (activeTab = 'insights') },
    { id: 'tab-plugins', label: 'Go to File Comparator Plugins', hint: '6', action: () => (activeTab = 'plugins') },
    { id: 'tab-auto', label: 'Go to Automation Rules & AI Agents', hint: '7', action: () => (activeTab = 'automation') },
    { id: 'theme', label: 'Toggle Dark / Light Theme', hint: 'UI', action: toggleTheme },
  ]);

  // Bootstrap app & WebSocket stream
  $effect(() => {
    try {
      const savedTheme = localStorage.getItem('wit.theme');
      if (savedTheme === 'light') {
        darkMode = false;
        document.documentElement.classList.remove('dark');
      }
      const savedTabs = localStorage.getItem('wit.openRepos');
      if (savedTabs) {
        const parsed = JSON.parse(savedTabs);
        if (Array.isArray(parsed)) {
          openTabs = parsed.filter((t) => t && typeof t.path === 'string' && typeof t.name === 'string');
        }
      }
    } catch {}
    (async () => {
      try {
        const [rec, cfg, runList] = await Promise.all([
          api.recentRepos(),
          api.automationConfig(),
          api.runs(40),
        ]);
        recentRepos = rec.repos;
        autoConfig = cfg;
        runs = runList;
        const initial = rec.default_repo || openTabs[0]?.path || rec.repos[0]?.path;
        if (initial) {
          currentRepo = initial;
          ensureRepoTab(initial);
          await refreshRepo();
        }
      } catch (e: unknown) {
        pushToast(e instanceof Error ? e.message : String(e), 'err');
      }
    })();

    const disconnect = connectLiveEvents((evt) => {
      if (evt.event === 'system_stats') {
        stats = evt;
      } else if (evt.event === 'clone_progress') {
        if (!activeCloneJobId || evt.job_id === activeCloneJobId) {
          cloneProgress = evt;
        }
      } else if (evt.event === 'repo_changed') {
        if (currentRepo && evt.repo_path.toLowerCase() === currentRepo.toLowerCase()) {
          refreshRepo();
        }
      } else if (evt.event === 'automation_run_updated') {
        const idx = runs.findIndex((r) => r.id === evt.id);
        if (idx >= 0) {
          runs = runs.map((r) => (r.id === evt.id ? evt : r));
        } else {
          runs = [evt, ...runs].slice(0, 60);
        }
      } else if (evt.event === 'ai_annotation_created') {
        annotations = [evt, ...annotations];
        pushToast(`AI Agent (${evt.agent_name}) reviewed ${evt.commit_sha.slice(0, 7)}`, 'ok');
      } else if (evt.event === 'git_command_log') {
        gitLiveLogs = [...gitLiveLogs.slice(-79), evt];
      } else if (evt.event === 'notification') {
        pushToast(`${evt.title}: ${evt.body}`, evt.severity === 'critical' ? 'err' : 'info');
      }
    });

    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        paletteOpen = !paletteOpen;
        return;
      }
      if ((e.ctrlKey || e.metaKey) && (e.key === '`' || e.code === 'Backquote')) {
        e.preventDefault();
        consoleOpen = !consoleOpen;
        return;
      }
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.ctrlKey || e.metaKey || e.altKey) {
        return;
      }
      if (e.key === '1') activeTab = 'graph';
      else if (e.key === '2') activeTab = 'changes';
      else if (e.key === '3') activeTab = 'tools';
      else if (e.key === '4') activeTab = 'compare';
      else if (e.key === '5') activeTab = 'insights';
      else if (e.key === '6') activeTab = 'plugins';
      else if (e.key === '7') activeTab = 'automation';
    };
    window.addEventListener('keydown', onKey);

    return () => {
      disconnect();
      window.removeEventListener('keydown', onKey);
    };
  });
</script>

<div class="h-screen w-screen flex flex-col bg-surface-0 text-text-1 overflow-hidden">
  <!-- Top Toolbar -->
  <header class="h-12 shrink-0 flex items-center justify-between gap-3 px-3 border-b border-border-subtle bg-surface-1/95 wit-glass z-20">
    <!-- Left: Brand + Repo Switcher + Clone -->
    <div class="flex items-center gap-2 min-w-0">
      <div class="flex items-center gap-2 pr-2.5 border-r border-border-subtle">
        <svg viewBox="0 0 32 32" class="w-7 h-7 shrink-0 drop-shadow-sm" aria-hidden="true">
          <defs>
            <linearGradient id="wit-b1" x1="0" y1="0" x2="32" y2="32" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stop-color="#0f172a" />
              <stop offset="100%" stop-color="#070b14" />
            </linearGradient>
          </defs>
          <rect x="1" y="1" width="30" height="30" rx="8" fill="url(#wit-b1)" stroke="#38bdf8" stroke-opacity="0.45" stroke-width="1.2" />
          <path d="M10 11v4c0 4 6 3 6 8m6-12v4c0 4-6 3-6 8" stroke="#38bdf8" stroke-width="2.1" fill="none" stroke-linecap="round" />
          <circle cx="10" cy="10" r="2.6" fill="#070b14" stroke="#38bdf8" stroke-width="1.7" />
          <circle cx="22" cy="10" r="2.6" fill="#070b14" stroke="#a78bfa" stroke-width="1.7" />
          <circle cx="16" cy="23" r="2.8" fill="#34d399" />
        </svg>
        <span class="font-extrabold tracking-tight text-sm text-text-1">wit</span>
      </div>

      <!-- Repo selector -->
      <select
        aria-label="Recent repositories"
        value={currentRepo}
        onchange={(e) => openRepoPath((e.target as HTMLSelectElement).value)}
        class="px-2.5 py-1.5 rounded-xl bg-surface-2 border border-border-subtle text-xs font-medium text-text-1 max-w-[200px] truncate"
      >
        {#if !currentRepo}
          <option value="">No repo selected</option>
        {/if}
        {#each recentRepos as r}
          <option value={r.path}>{r.name}</option>
        {/each}
      </select>

      <button
        onclick={promptOpenLocal}
        title="Open or Init local repository"
        class="p-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
      >
        <FolderOpen class="w-3.5 h-3.5" />
      </button>

      <button
        onclick={() => {
          cloneProgress = null;
          cloneOpen = true;
        }}
        class="px-3 py-1.5 rounded-xl bg-accent/15 text-accent hover:bg-accent/25 border border-accent/25 text-xs font-semibold flex items-center gap-1.5 transition-all active:scale-95"
      >
        <GitFork class="w-3.5 h-3.5" /> Clone
      </button>

      {#if repoInfo}
        <div class="hidden lg:flex items-center gap-1.5 px-2.5 py-1 rounded-xl bg-surface-0 border border-border-subtle text-xs font-mono">
          <GitBranch class="w-3.5 h-3.5 text-ok" />
          <span class="text-text-1 font-semibold">{repoInfo.head_branch ?? repoInfo.head_sha?.slice(0, 7) ?? 'unborn'}</span>
          {#if repoInfo.is_partial_clone}
            <span
              class="ml-1 px-1.5 py-0.5 rounded bg-accent/15 text-accent text-[10px] font-sans font-semibold flex items-center gap-0.5"
              title={`Partial clone filter: ${repoInfo.partial_filter}`}
            >
              <FolderTree class="w-3 h-3" /> Tree-Only
            </span>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Center/Right: Sync + Automation Toggle + Command Palette + Theme -->
    <div class="flex items-center gap-1.5">
      {#if currentRepo}
        <div class="flex items-center rounded-xl bg-surface-2 border border-border-subtle p-0.5">
          <button
            onclick={() => doSync('fetch')}
            disabled={syncing}
            class="px-2.5 py-1 rounded-lg text-xs text-text-2 hover:text-text-1 hover:bg-surface-1 flex items-center gap-1 transition-colors"
            title="Fetch all remotes"
          >
            <RefreshCw class="w-3.5 h-3.5 {syncing ? 'animate-spin text-accent' : ''}" />
            <span class="hidden sm:inline">Fetch</span>
          </button>
          <button
            onclick={() => doSync('pull')}
            disabled={syncing}
            class="px-2.5 py-1 rounded-lg text-xs text-text-2 hover:text-text-1 hover:bg-surface-1 flex items-center gap-1 transition-colors"
            title="Pull from upstream"
          >
            <ArrowDownToLine class="w-3.5 h-3.5" />
            <span class="hidden sm:inline">Pull</span>
            {#if (repoInfo?.behind ?? 0) > 0}
              <span class="px-1 rounded bg-amber-500/20 text-warn font-mono tabular-nums text-[10px]">{repoInfo?.behind}</span>
            {/if}
          </button>
          <button
            onclick={() => doSync('push')}
            disabled={syncing}
            class="px-2.5 py-1 rounded-lg text-xs text-text-2 hover:text-text-1 hover:bg-surface-1 flex items-center gap-1 transition-colors"
            title="Push to remote"
          >
            <ArrowUpFromLine class="w-3.5 h-3.5" />
            <span class="hidden sm:inline">Push</span>
            {#if (repoInfo?.ahead ?? 0) > 0}
              <span class="px-1 rounded bg-accent/20 text-accent font-mono tabular-nums text-[10px]">{repoInfo?.ahead}</span>
            {/if}
          </button>
        </div>
      {/if}

      <!-- Live Automation Mode Quick Switch -->
      <button
        onclick={toggleAutomationMaster}
        title="Toggle background Automation Mode"
        class="px-2.5 py-1.5 rounded-xl border text-xs font-semibold flex items-center gap-2 transition-all {autoConfig.enabled
          ? 'bg-emerald-500/15 border-emerald-500/40 text-ok'
          : 'bg-surface-2 border-border-subtle text-text-2 hover:text-text-1'}"
      >
        <span class="w-2 h-2 rounded-full {autoConfig.enabled ? 'bg-ok wit-pulse-dot' : 'bg-text-3'}"></span>
        <span class="hidden md:inline">Auto</span>
      </button>

      <button
        onclick={() => (paletteOpen = true)}
        class="px-2.5 py-1.5 rounded-xl bg-surface-2 border border-border-subtle text-xs text-text-2 hover:text-text-1 flex items-center gap-1.5"
        title="Command Palette (Ctrl+K)"
      >
        <Command class="w-3.5 h-3.5" />
        <kbd class="hidden sm:inline text-[10px] font-mono text-text-3">Ctrl+K</kbd>
      </button>

      <button
        onclick={toggleTheme}
        class="p-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1"
        title="Toggle theme"
      >
        {#if darkMode}
          <Sun class="w-3.5 h-3.5" />
        {:else}
          <Moon class="w-3.5 h-3.5" />
        {/if}
      </button>
    </div>
  </header>

  <!-- Multi-Repo Tab Bar -->
  {#if openTabs.length > 0}
    <div class="h-8 shrink-0 px-2 border-b border-border-subtle bg-surface-0 flex items-center gap-1 overflow-x-auto">
      {#each openTabs as tab (tab.path)}
        {@const isActive = currentRepo.toLowerCase() === tab.path.toLowerCase()}
        <div
          class="group flex items-center gap-1.5 pl-2.5 pr-1 py-0.5 rounded-lg text-[11px] transition-colors shrink-0 max-w-[200px] border {isActive
            ? 'bg-surface-1 border-border-strong text-text-1 font-semibold shadow-2xs'
            : 'border-transparent text-text-2 hover:bg-surface-1/70 hover:text-text-1'}"
        >
          <button
            type="button"
            onclick={() => !isActive && openRepoPath(tab.path, true)}
            title={tab.path}
            class="flex items-center gap-1.5 min-w-0 truncate"
          >
            <span class="w-1.5 h-1.5 rounded-full shrink-0 {isActive ? 'bg-accent' : 'bg-text-3/50'}"></span>
            <span class="truncate">{tab.name}</span>
          </button>
          <button
            type="button"
            onclick={() => closeRepoTab(tab.path)}
            title="Close repository tab"
            aria-label={`Close ${tab.name}`}
            class="p-0.5 rounded hover:bg-surface-3 text-text-3 hover:text-text-1 opacity-60 group-hover:opacity-100 shrink-0"
          >
            <X class="w-3 h-3" />
          </button>
        </div>
      {/each}
      <button
        type="button"
        onclick={promptOpenLocal}
        title="Open another repository in a new tab"
        class="p-1 rounded-lg text-text-3 hover:text-text-1 hover:bg-surface-1 transition-colors shrink-0"
      >
        <Plus class="w-3.5 h-3.5" />
      </button>
    </div>
  {/if}

  <!-- Repo Special State Alert (Merge / Rebase / Bisect in progress) -->
  {#if repoInfo && repoInfo.state !== 'clean'}
    <div class="px-4 py-1.5 bg-amber-500/12 border-b border-amber-500/30 flex items-center justify-between text-xs text-warn">
      <div class="flex items-center gap-2 font-medium">
        <AlertTriangle class="w-4 h-4" />
        <span>Repository state: <strong class="uppercase">{repoInfo.state.replace('_', ' ')}</strong> in progress</span>
      </div>
      <div class="flex gap-2">
        {#if repoInfo.state === 'merging'}
          <button
            onclick={async () => {
              await api.mergeAbort(currentRepo);
              refreshRepo();
            }}
            class="px-2.5 py-0.5 rounded bg-red-500/15 text-err hover:bg-red-500/25 font-medium"
          >
            Abort Merge
          </button>
        {:else if repoInfo.state === 'rebasing'}
          <button
            onclick={async () => {
              await api.rebaseAction(currentRepo, 'continue');
              refreshRepo();
            }}
            class="px-2.5 py-0.5 rounded bg-emerald-500/15 text-ok hover:bg-emerald-500/25 font-medium"
          >
            Continue Rebase
          </button>
          <button
            onclick={async () => {
              await api.rebaseAction(currentRepo, 'abort');
              refreshRepo();
            }}
            class="px-2.5 py-0.5 rounded bg-red-500/15 text-err hover:bg-red-500/25 font-medium"
          >
            Abort Rebase
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <!-- Main Workspace -->
  <div class="flex-1 flex overflow-hidden">
    <!-- Left Navigation Rail -->
    <nav class="w-14 shrink-0 border-r border-border-subtle bg-surface-1 flex flex-col items-center py-3 gap-2">
      {#each [
        { id: 'graph' as ActiveTab, title: 'History & Graph (1)', Icon: GitCommitHorizontal, badge: 0 },
        { id: 'changes' as ActiveTab, title: 'Changes & Staging (2)', Icon: FileDiff, badge: dirtyCount },
        { id: 'tools' as ActiveTab, title: 'Branches, Reflog, Tree & Bisect (3)', Icon: Wrench, badge: 0 },
        { id: 'compare' as ActiveTab, title: 'Compare Refs & Patch Export (4)', Icon: GitCompareArrows, badge: 0 },
        { id: 'insights' as ActiveTab, title: 'Repository Insights & Pulse (5)', Icon: Activity, badge: 0 },
        { id: 'plugins' as ActiveTab, title: 'Comparator Plugins (6)', Icon: Puzzle, badge: 0 },
        { id: 'automation' as ActiveTab, title: 'Automation & AI Workflows (7)', Icon: Zap, badge: 0 },
      ] as nav}
        <button
          onclick={() => (activeTab = nav.id)}
          title={nav.title}
          class="relative w-10 h-10 rounded-xl flex items-center justify-center transition-all {activeTab === nav.id
            ? 'bg-accent/14 text-accent shadow-xs ring-1 ring-accent/25'
            : 'text-text-2 hover:text-text-1 hover:bg-surface-2'}"
        >
          {#if activeTab === nav.id}
            <span class="absolute -left-2 top-2 bottom-2 w-1 rounded-r-full bg-accent"></span>
          {/if}
          <nav.Icon class="w-5 h-5" />
          {#if nav.badge > 0}
            <span class="absolute -top-1 -right-1 min-w-[18px] h-[18px] px-1 rounded-full bg-accent text-on-accent text-[10px] font-bold tabular-nums flex items-center justify-center shadow-xs">
              {nav.badge}
            </span>
          {/if}
        </button>
      {/each}
    </nav>

    <!-- Active Content Area + Slide-Up Console -->
    <div class="flex-1 min-w-0 flex flex-col overflow-hidden">
      <main class="flex-1 overflow-hidden relative">
        {#key activeTab}
          <div in:fade={{ duration: 110 }} class="h-full w-full">
            {#if !currentRepo && (activeTab === 'graph' || activeTab === 'changes' || activeTab === 'tools' || activeTab === 'compare' || activeTab === 'insights')}
              <div class="h-full flex flex-col items-center justify-center gap-4 text-center p-6">
                <div class="w-16 h-16 rounded-2xl bg-gradient-to-br from-accent/20 to-accent-2/20 border border-accent/30 flex items-center justify-center wit-card">
                  <GitBranch class="w-8 h-8 text-accent" />
                </div>
                <div class="space-y-1">
                  <h1 class="text-lg font-bold text-text-1">Welcome to wit</h1>
                  <p class="text-xs text-text-2 max-w-md">
                    Ultra-low-footprint Web Git Client with Tree-Info-Only partial cloning, syntax-highlighted comparator plugins, insights analytics, and AI workflow automation.
                  </p>
                </div>
                <div class="flex gap-2.5">
                  <button
                    onclick={() => (cloneOpen = true)}
                    class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5 shadow-md shadow-accent/20 hover:brightness-110 transition-all"
                  >
                    <GitFork class="w-4 h-4" /> Clone Repository
                  </button>
                  <button
                    onclick={promptOpenLocal}
                    class="px-4 py-2 rounded-xl bg-surface-1 border border-border-strong text-text-1 text-xs font-medium flex items-center gap-1.5 hover:bg-surface-2 wit-card transition-all"
                  >
                    <FolderOpen class="w-4 h-4" /> Open Local Repo
                  </button>
                </div>
              </div>
            {:else if activeTab === 'graph'}
              <CommitGraph
                repo={currentRepo}
                {branches}
                {annotations}
                {refreshSeq}
                onRepoMutated={refreshRepo}
                onToast={pushToast}
                onOpenRebase={(ontoSha, commits) => (rebaseState = { open: true, ontoSha, commits })}
                onOpenFileHistory={(p) => (fileHistoryPath = p)}
                onCompareRef={openCompareRefs}
              />
            {:else if activeTab === 'changes'}
              <ChangesView
                repo={currentRepo}
                status={repoStatus}
                onRepoMutated={refreshRepo}
                onToast={pushToast}
                onOpenFileHistory={(p) => (fileHistoryPath = p)}
              />
            {:else if activeTab === 'tools'}
              <BranchesToolsView
                repo={currentRepo}
                {branches}
                {refreshSeq}
                onRepoMutated={refreshRepo}
                onToast={pushToast}
                onOpenFileHistory={(p) => (fileHistoryPath = p)}
              />
            {:else if activeTab === 'compare'}
              <CompareView
                repo={currentRepo}
                {branches}
                initialBase={compareRefsState.base}
                initialHead={compareRefsState.head}
                onOpenFileHistory={(p) => (fileHistoryPath = p)}
                onToast={pushToast}
              />
            {:else if activeTab === 'insights'}
              <InsightsView
                repo={currentRepo}
                {refreshSeq}
                onOpenFileHistory={(p) => (fileHistoryPath = p)}
                onToast={pushToast}
              />
            {:else if activeTab === 'plugins'}
              <PluginsView onToast={pushToast} />
            {:else if activeTab === 'automation'}
              <AutomationView
                repo={currentRepo}
                config={autoConfig}
                {runs}
                {annotations}
                onConfigChanged={(cfg) => (autoConfig = cfg)}
                onToast={pushToast}
              />
            {/if}
          </div>
        {/key}
      </main>

      <!-- Slide-Up Safe Git Console Drawer (Ctrl+`) -->
      <ConsoleDrawer
        open={consoleOpen}
        repo={currentRepo}
        liveLogs={gitLiveLogs}
        onClose={() => (consoleOpen = false)}
        onRepoMutated={refreshRepo}
      />
    </div>
  </div>

  <!-- Minimal Resource Footprint Status Bar -->
  <footer class="h-7 shrink-0 px-3 border-t border-border-subtle bg-surface-1 flex items-center justify-between text-[11px] text-text-2 font-mono tabular-nums">
    <div class="flex items-center gap-3 truncate">
      <button
        type="button"
        onclick={() => (consoleOpen = !consoleOpen)}
        title="Toggle Safe Git Console (Ctrl+`)"
        class="px-1.5 py-0.5 rounded flex items-center gap-1 transition-colors shrink-0 {consoleOpen
          ? 'bg-accent/18 text-accent'
          : 'hover:bg-surface-2 text-text-2 hover:text-text-1'}"
      >
        <Terminal class="w-3 h-3" />
        <span>Console</span>
      </button>
      <span class="truncate">{currentRepo || 'No repository loaded'}</span>
      {#if repoInfo?.remotes[0]}
        <span class="hidden md:inline text-text-3 truncate max-w-xs">{repoInfo.remotes[0].fetch_url}</span>
      {/if}
    </div>
    <div class="flex items-center gap-3 shrink-0">
      <span class="flex items-center gap-1 text-ok" title="Backend process resident memory (RSS)">
        <MemoryStick class="w-3 h-3" /> {stats.rss_mb.toFixed(1)} MB
      </span>
      <span class="flex items-center gap-1 text-accent" title="Backend process CPU usage">
        <Cpu class="w-3 h-3" /> {stats.cpu_percent.toFixed(1)}%
      </span>
      <span class="hidden sm:inline text-text-3">Watching {stats.watched_repos} repo(s)</span>
    </div>
  </footer>
</div>

<!-- Modals -->
<OpenRepoModal
  open={openRepoModal}
  {currentRepo}
  {recentRepos}
  onClose={() => (openRepoModal = false)}
  onOpened={(rp) => openRepoPath(rp)}
/>

<CloneModal
  open={cloneOpen}
  activeProgress={cloneProgress}
  onClose={() => (cloneOpen = false)}
  onJobStarted={(jobId) => (activeCloneJobId = jobId)}
  onCloned={(rp) => openRepoPath(rp)}
/>

<RebaseModal
  open={rebaseState.open}
  repo={currentRepo}
  ontoSha={rebaseState.ontoSha}
  initialCommits={rebaseState.commits}
  onClose={() => (rebaseState.open = false)}
  onDone={refreshRepo}
  onToast={pushToast}
/>

<FileHistoryModal
  open={fileHistoryPath !== null}
  repo={currentRepo}
  path={fileHistoryPath ?? ''}
  onClose={() => (fileHistoryPath = null)}
/>

<CommandPalette open={paletteOpen} items={paletteItems} onClose={() => (paletteOpen = false)} />

<!-- Dual-Theme Crisp Animated Toasts -->
<div class="fixed bottom-9 right-4 z-50 flex flex-col gap-2 pointer-events-none">
  {#each toasts as t (t.id)}
    <div
      transition:fly={{ x: 24, duration: 180 }}
      class="pointer-events-auto px-3.5 py-2.5 rounded-xl border text-xs font-medium shadow-xl wit-glass flex items-center gap-2 {t.tone === 'err'
        ? 'bg-red-50/95 dark:bg-red-950/90 border-red-300 dark:border-red-500/40 text-red-800 dark:text-red-200'
        : t.tone === 'ok'
          ? 'bg-emerald-50/95 dark:bg-emerald-950/90 border-emerald-300 dark:border-emerald-500/40 text-emerald-800 dark:text-emerald-200'
          : 'bg-surface-1/95 border-border-strong text-text-1'}"
    >
      <span class="w-2 h-2 rounded-full shrink-0 {t.tone === 'err' ? 'bg-err' : t.tone === 'ok' ? 'bg-ok' : 'bg-accent'}"></span>
      <span>{t.msg}</span>
    </div>
  {/each}
</div>
