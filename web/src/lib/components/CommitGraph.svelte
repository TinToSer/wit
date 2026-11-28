<script lang="ts">
  import {
    Search,
    Sparkles,
    GitCommitHorizontal,
    GitBranch,
    Tag,
    RotateCcw,
    GitMerge,
    Copy,
    Bot,
    ChevronRight,
    Layers,
    Filter,
    Loader2,
    FolderSearch,
    History,
    GitCompareArrows,
    Download,
    CheckCircle2,
    AlertTriangle,
  } from 'lucide-svelte';
  import { api } from '../api';
  import ComparatorHost from './ComparatorHost.svelte';
  import SplitHandle from './SplitHandle.svelte';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import InputActionModal from './InputActionModal.svelte';
  import type { AiAnnotation, BranchInfo, CommitDetail, CommitNode } from '../types';

  interface Props {
    repo: string;
    branches: BranchInfo[];
    annotations: AiAnnotation[];
    refreshSeq: number;
    onRepoMutated: () => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
    onOpenRebase: (baseSha: string, commits: CommitNode[]) => void;
    onOpenFileHistory?: (path: string) => void;
    onCompareRef?: (base: string, head: string) => void;
  }

  let {
    repo,
    branches,
    annotations,
    refreshSeq,
    onRepoMutated,
    onToast,
    onOpenRebase,
    onOpenFileHistory,
    onCompareRef,
  }: Props = $props();

  const ROW_H = 38;
  const LANE_W = 16;
  const DARK_COLORS = [
    '#38bdf8', '#a78bfa', '#34d399', '#fbbf24', '#f472b6', '#fb7185',
    '#2dd4bf', '#60a5fa', '#c084fc', '#4ade80', '#facc15', '#fb923c',
  ];
  const LIGHT_COLORS = [
    '#0284c7', '#7c3aed', '#059669', '#d97706', '#db2777', '#e11d48',
    '#0d9488', '#2563eb', '#9333ea', '#16a34a', '#ca8a04', '#ea580c',
  ];

  // Persisted resizable split panel widths
  let leftPaneWidth = $state(Number(localStorage.getItem('wit.graph.leftWidth')) || 520);
  let filesPaneWidth = $state(Number(localStorage.getItem('wit.graph.filesWidth')) || 235);

  function setLeftPaneWidth(w: number) {
    leftPaneWidth = w;
    try { localStorage.setItem('wit.graph.leftWidth', String(w)); } catch {}
  }

  function setFilesPaneWidth(w: number) {
    filesPaneWidth = w;
    try { localStorage.setItem('wit.graph.filesWidth', String(w)); } catch {}
  }

  let commits = $state<CommitNode[]>([]);
  let maxLanes = $state(1);
  let hasMore = $state(false);
  let loading = $state(false);

  // Filters
  let search = $state('');
  let branchFilter = $state('');
  let pathFilter = $state('');
  let diffRegex = $state('');
  let showFilters = $state(false);

  // Selected commit + file diff
  let selectedSha = $state<string | null>(null);
  let detail = $state<CommitDetail | null>(null);
  let selectedFile = $state<{ path: string; old_path: string | null } | null>(null);
  let detailLoading = $state(false);

  // Right-click context menu state
  let ctxMenu = $state<{ x: number; y: number; commit: CommitNode } | null>(null);

  // InputActionModal state (replaces window.prompt for branch / tag)
  let inputModal = $state<{
    open: boolean;
    kind: 'branch' | 'tag';
    sha: string;
    title: string;
    label: string;
    placeholder: string;
    confirmLabel: string;
  }>({
    open: false,
    kind: 'branch',
    sha: '',
    title: '',
    label: '',
    placeholder: '',
    confirmLabel: 'Create',
  });

  // Quick AI review popover state
  let aiReviewing = $state(false);
  let aiProvider = $state<'ollama' | 'open_ai_compatible' | 'gemini' | 'anthropic' | 'cli_agent'>('ollama');
  let aiModel = $state('llama3.2');
  let aiCliCmd = $state('');
  let showAiMenu = $state(false);
  let aiCliPickerOpen = $state(false);

  // Virtualized scrolling & Canvas
  let scrollEl = $state<HTMLDivElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let scrollTop = $state(0);
  let viewHeight = $state(600);

  let graphWidth = $derived(Math.max(44, Math.min(maxLanes, 14) * LANE_W + 22));
  let startIdx = $derived(Math.max(0, Math.floor(scrollTop / ROW_H) - 6));
  let endIdx = $derived(Math.min(commits.length, Math.ceil((scrollTop + viewHeight) / ROW_H) + 8));
  let visibleCommits = $derived(commits.slice(startIdx, endIdx));

  let annotationsBySha = $derived.by(() => {
    const map = new Map<string, AiAnnotation[]>();
    for (const a of annotations) {
      const list = map.get(a.commit_sha) ?? [];
      list.push(a);
      map.set(a.commit_sha, list);
    }
    return map;
  });

  async function loadGraph(append = false) {
    if (!repo) return;
    loading = true;
    try {
      const page = await api.commitGraph({
        repo,
        limit: 250,
        skip: append ? commits.length : 0,
        branch: branchFilter || undefined,
        search: search || undefined,
        path: pathFilter || undefined,
        diff_regex: diffRegex || undefined,
        all_refs: !branchFilter,
      });
      if (append) {
        commits = [...commits, ...page.commits];
        maxLanes = Math.max(maxLanes, page.max_lanes);
      } else {
        commits = page.commits;
        maxLanes = page.max_lanes;
        if (!selectedSha && commits.length > 0) {
          selectCommit(commits[0].sha);
        }
      }
      hasMore = page.has_more;
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      loading = false;
    }
  }

  async function selectCommit(sha: string) {
    selectedSha = sha;
    detailLoading = true;
    selectedFile = null;
    try {
      const d = await api.commitDetail(repo, sha);
      detail = d;
      if (d.files.length > 0) {
        selectedFile = { path: d.files[0].path, old_path: d.files[0].old_path };
      }
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      detailLoading = false;
    }
  }

  function stepCommit(delta: number) {
    if (commits.length === 0) return;
    const curIdx = selectedSha ? commits.findIndex((c) => c.sha === selectedSha) : -1;
    const nextIdx = Math.max(0, Math.min(commits.length - 1, curIdx < 0 ? 0 : curIdx + delta));
    const target = commits[nextIdx];
    if (!target || target.sha === selectedSha) return;
    selectCommit(target.sha);
    if (scrollEl) {
      const rowTop = nextIdx * ROW_H;
      const rowBot = rowTop + ROW_H;
      if (rowTop < scrollEl.scrollTop) {
        scrollEl.scrollTop = rowTop;
      } else if (rowBot > scrollEl.scrollTop + scrollEl.clientHeight) {
        scrollEl.scrollTop = rowBot - scrollEl.clientHeight;
      }
    }
  }

  function openContextMenu(e: MouseEvent, commit: CommitNode) {
    e.preventDefault();
    selectCommit(commit.sha);
    const menuW = 228;
    const menuH = 380;
    const x = Math.min(e.clientX, Math.max(8, window.innerWidth - menuW - 8));
    const y = Math.min(e.clientY, Math.max(8, window.innerHeight - menuH - 8));
    ctxMenu = { x, y, commit };
  }

  function drawCanvas() {
    if (!canvasEl) return;
    const dpr = window.devicePixelRatio || 1;
    const w = graphWidth;
    const h = viewHeight;
    if (canvasEl.width !== Math.floor(w * dpr) || canvasEl.height !== Math.floor(h * dpr)) {
      canvasEl.width = Math.floor(w * dpr);
      canvasEl.height = Math.floor(h * dpr);
    }
    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;

    const isDark = document.documentElement.classList.contains('dark');
    const palette = isDark ? DARK_COLORS : LIGHT_COLORS;
    const surfaceBg =
      getComputedStyle(document.documentElement).getPropertyValue('--wit-surface-1').trim() || '#0f121a';

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.lineCap = 'round';

    const laneX = (lane: number) => 14 + lane * LANE_W;

    for (let i = startIdx; i < endIdx; i++) {
      const c = commits[i];
      if (!c) continue;
      const y = i * ROW_H - scrollTop + ROW_H / 2;
      const topY = y - ROW_H / 2;
      const botY = y + ROW_H / 2;

      for (const edge of c.edges) {
        ctx.strokeStyle = palette[edge.color_idx % palette.length];
        ctx.lineWidth = 2;
        ctx.beginPath();
        const x1 = laneX(edge.from_lane);
        const x2 = laneX(edge.to_lane);
        if (edge.kind === 'pass_through') {
          ctx.moveTo(x1, topY);
          ctx.lineTo(x1, botY);
        } else if (edge.kind === 'from_child') {
          ctx.moveTo(x1, topY);
          ctx.bezierCurveTo(x1, y, x2, topY + 6, x2, y);
        } else {
          ctx.moveTo(x1, y);
          if (x1 === x2) {
            ctx.lineTo(x2, botY);
          } else {
            ctx.bezierCurveTo(x1, botY - 4, x2, y + 4, x2, botY);
          }
        }
        ctx.stroke();
      }

      const cx = laneX(c.lane);
      const col = palette[c.color_idx % palette.length];
      const isSelected = c.sha === selectedSha;

      if (isSelected) {
        ctx.beginPath();
        ctx.arc(cx, y, 7.5, 0, Math.PI * 2);
        ctx.fillStyle = `${col}33`;
        ctx.fill();
      }

      ctx.beginPath();
      ctx.arc(cx, y, c.parents.length > 1 ? 4.8 : 4, 0, Math.PI * 2);
      ctx.fillStyle = c.parents.length > 1 ? surfaceBg : col;
      ctx.fill();
      ctx.lineWidth = 2;
      ctx.strokeStyle = col;
      ctx.stroke();
    }
  }

  $effect(() => {
    void repo;
    void refreshSeq;
    loadGraph(false);
  });

  $effect(() => {
    void commits;
    void scrollTop;
    void viewHeight;
    void selectedSha;
    void graphWidth;
    requestAnimationFrame(drawCanvas);
  });

  // Immediately repaint graph lane palette when dark/light theme toggles
  $effect(() => {
    const obs = new MutationObserver(() => requestAnimationFrame(drawCanvas));
    obs.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    return () => obs.disconnect();
  });

  // Keyboard navigation (j/k, ArrowDown/ArrowUp) & dismiss context menu on Escape / outside click
  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        ctxMenu = null;
        showAiMenu = false;
        return;
      }
      if (inputModal.open || aiCliPickerOpen) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.ctrlKey || e.metaKey || e.altKey) {
        return;
      }
      if (e.key === 'j' || e.key === 'ArrowDown') {
        e.preventDefault();
        stepCommit(1);
      } else if (e.key === 'k' || e.key === 'ArrowUp') {
        e.preventDefault();
        stepCommit(-1);
      }
    };
    const onClick = () => {
      ctxMenu = null;
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('click', onClick);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('click', onClick);
    };
  });

  function formatRelTime(ts: number) {
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - ts);
    if (diff < 60) return `${diff}s ago`;
    if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
    if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
    if (diff < 2592000) return `${Math.floor(diff / 86400)}d ago`;
    return new Date(ts * 1000).toLocaleDateString();
  }

  function promptInputAction(kind: 'branch' | 'tag', sha: string) {
    ctxMenu = null;
    if (kind === 'branch') {
      inputModal = {
        open: true,
        kind: 'branch',
        sha,
        title: `Create Branch at ${sha.slice(0, 7)}`,
        label: 'New branch name (will switch to it immediately)',
        placeholder: 'feat/my-branch',
        confirmLabel: 'Create & Checkout',
      };
    } else {
      inputModal = {
        open: true,
        kind: 'tag',
        sha,
        title: `Create Tag at ${sha.slice(0, 7)}`,
        label: 'Tag name',
        placeholder: 'v0.2.0',
        confirmLabel: 'Create Tag',
      };
    }
  }

  async function handleInputConfirm(name: string) {
    try {
      if (inputModal.kind === 'branch') {
        await api.createBranch(repo, name, inputModal.sha, true);
        onToast(`Created & switched to ${name}`, 'ok');
      } else {
        await api.createTag(repo, name, inputModal.sha);
        onToast(`Created tag ${name}`, 'ok');
      }
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function exportCommitPatch(sha: string) {
    ctxMenu = null;
    try {
      const res = await api.exportPatch(repo, sha);
      const blob = new Blob([res.patch], { type: 'text/x-patch;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `${sha.slice(0, 7)}.patch`;
      a.click();
      URL.revokeObjectURL(url);
      onToast(`Exported ${a.download}`, 'ok');
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function runQuickAction(
    action: 'checkout' | 'cherry-pick' | 'revert' | 'reset-soft' | 'reset-mixed' | 'reset-hard' | 'branch' | 'tag',
    sha: string
  ) {
    ctxMenu = null;
    if (action === 'branch' || action === 'tag') {
      promptInputAction(action, sha);
      return;
    }
    try {
      if (action === 'checkout') {
        await api.checkout(repo, sha);
        onToast(`Checked out ${sha.slice(0, 7)}`, 'ok');
      } else if (action === 'cherry-pick') {
        await api.cherryPick(repo, sha);
        onToast(`Cherry-picked ${sha.slice(0, 7)}`, 'ok');
      } else if (action === 'revert') {
        await api.revert(repo, sha);
        onToast(`Reverted ${sha.slice(0, 7)}`, 'ok');
      } else if (action === 'reset-soft' || action === 'reset-mixed' || action === 'reset-hard') {
        const mode = action === 'reset-soft' ? 'soft' : action === 'reset-hard' ? 'hard' : 'mixed';
        await api.reset(repo, sha, mode);
        onToast(`Reset (${mode}) to ${sha.slice(0, 7)}`, 'ok');
      }
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function triggerAiReview(sha: string) {
    aiReviewing = true;
    showAiMenu = false;
    try {
      await api.quickAiReview({
        repo,
        commit_sha: sha,
        provider: aiProvider,
        model: aiModel,
        cli_command: aiProvider === 'cli_agent' ? aiCliCmd : undefined,
      });
      onToast('AI review annotation saved to commit!', 'ok');
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      aiReviewing = false;
    }
  }
</script>

<div class="flex h-full overflow-hidden">
  <!-- Left: Resizable Graph List -->
  <div
    style="width: {leftPaneWidth}px;"
    class="shrink-0 flex flex-col bg-surface-1 overflow-hidden"
  >
    <!-- Filter Bar -->
    <div class="p-2.5 border-b border-border-subtle space-y-2">
      <div class="flex items-center gap-2">
        <div class="flex-1 flex items-center gap-2 px-2.5 py-1.5 rounded-xl bg-surface-0 border border-border-strong focus-within:border-accent">
          <Search class="w-3.5 h-3.5 text-text-3" />
          <input
            type="text"
            bind:value={search}
            onkeydown={(e) => e.key === 'Enter' && loadGraph(false)}
            placeholder="Search commits (Enter) · j/k nav..."
            class="flex-1 bg-transparent text-xs text-text-1 placeholder:text-text-3 focus:outline-none"
          />
        </div>
        <select
          aria-label="Filter commits by branch"
          bind:value={branchFilter}
          onchange={() => loadGraph(false)}
          class="px-2.5 py-1.5 rounded-xl bg-surface-0 border border-border-strong text-xs text-text-1 max-w-[140px]"
        >
          <option value="">All branches</option>
          {#each branches as b}
            <option value={b.name}>{b.name}</option>
          {/each}
        </select>
        <button
          onclick={() => (showFilters = !showFilters)}
          class="p-1.5 rounded-xl border border-border-strong {showFilters
            ? 'bg-accent/15 text-accent border-accent/40'
            : 'bg-surface-0 text-text-2 hover:text-text-1'}"
          title="Advanced path & diff regex filters"
        >
          <Filter class="w-3.5 h-3.5" />
        </button>
      </div>

      {#if showFilters}
        <div class="grid grid-cols-2 gap-2">
          <input
            type="text"
            bind:value={pathFilter}
            onkeydown={(e) => e.key === 'Enter' && loadGraph(false)}
            placeholder="File path filter (e.g. src/)"
            class="px-2.5 py-1.5 rounded-lg bg-surface-0 border border-border-subtle text-xs font-mono text-text-1"
          />
          <input
            type="text"
            bind:value={diffRegex}
            onkeydown={(e) => e.key === 'Enter' && loadGraph(false)}
            placeholder="Diff content regex (-G)"
            class="px-2.5 py-1.5 rounded-lg bg-surface-0 border border-border-subtle text-xs font-mono text-text-1"
          />
        </div>
      {/if}
    </div>

    <!-- Virtualized Commit Rows + Canvas Overlay -->
    <div
      bind:this={scrollEl}
      bind:clientHeight={viewHeight}
      onscroll={() => {
        if (!scrollEl) return;
        scrollTop = scrollEl.scrollTop;
        if (hasMore && !loading && scrollEl.scrollTop + scrollEl.clientHeight > scrollEl.scrollHeight - 240) {
          loadGraph(true);
        }
      }}
      class="flex-1 overflow-y-auto relative select-none"
    >
      <canvas
        bind:this={canvasEl}
        style="width: {graphWidth}px; height: {viewHeight}px;"
        class="sticky top-0 left-0 pointer-events-none z-10 block"
      ></canvas>

      <div
        class="absolute top-0 left-0 right-0"
        style="height: {commits.length * ROW_H}px;"
      >
        {#each visibleCommits as commit, idx (commit.sha)}
          {@const rowIdx = startIdx + idx}
          {@const isSelected = commit.sha === selectedSha}
          {@const aiNotes = annotationsBySha.get(commit.sha) ?? []}
          <button
            type="button"
            onclick={() => selectCommit(commit.sha)}
            oncontextmenu={(e) => openContextMenu(e, commit)}
            style="transform: translateY({rowIdx * ROW_H}px); height: {ROW_H}px; padding-left: {graphWidth + 4}px;"
            class="absolute top-0 left-0 right-0 w-full text-left flex items-center gap-2 pr-3 cursor-pointer border-b border-border-subtle/50 transition-colors {isSelected
              ? 'bg-accent/14'
              : 'hover:bg-surface-2/70'}"
          >
            {#each commit.refs.slice(0, 3) as r}
              <span
                class="shrink-0 px-1.5 py-0.5 rounded-md text-[10px] font-semibold font-mono flex items-center gap-1 {r.is_head
                  ? 'bg-accent text-on-accent'
                  : r.kind === 'tag'
                    ? 'bg-amber-500/15 text-warn border border-amber-500/30'
                    : r.kind === 'remote_branch'
                      ? 'bg-accent-2/15 text-accent-2 border border-accent-2/30'
                      : 'bg-emerald-500/15 text-ok border border-emerald-500/30'}"
              >
                {r.name}
              </span>
            {/each}

            {#if aiNotes.length > 0}
              <span
                class="shrink-0 px-1.5 py-0.5 rounded-md text-[10px] font-semibold bg-accent-2/20 text-accent-2 flex items-center gap-0.5"
                title={aiNotes[0].summary}
              >
                <Bot class="w-3 h-3" /> AI
              </span>
            {/if}

            <span class="flex-1 truncate text-xs font-medium text-text-1">{commit.subject}</span>
            <span class="shrink-0 font-mono text-[11px] text-text-3">{commit.short_sha}</span>
            <span class="shrink-0 text-[11px] text-text-3 hidden xl:inline w-24 truncate text-right">{commit.author_name}</span>
            <span class="shrink-0 text-[10px] text-text-3 w-14 text-right tabular-nums">{formatRelTime(commit.author_time)}</span>
          </button>
        {/each}
      </div>

      {#if commits.length === 0 && !loading}
        <div class="absolute inset-0 flex flex-col items-center justify-center text-text-3 text-xs gap-2">
          <GitCommitHorizontal class="w-7 h-7 opacity-40" />
          <span>No commits found matching current filter</span>
        </div>
      {/if}
    </div>
  </div>

  <!-- Draggable Split Divider Bar between Graph & Inspector -->
  <SplitHandle
    size={leftPaneWidth}
    min={280}
    max={920}
    defaultSize={520}
    onResize={setLeftPaneWidth}
    label="Resize commit graph and inspector panes"
  />

  <!-- Right: Commit Inspector + Resizable File Comparator -->
  <div class="flex-1 min-w-0 flex flex-col overflow-hidden bg-surface-0">
    {#if detailLoading}
      <div class="flex items-center justify-center h-full text-xs text-text-2 gap-2">
        <Loader2 class="w-4 h-4 animate-spin text-accent" /> Loading commit...
      </div>
    {:else if detail}
      {@const c = detail.commit}
      {@const commitNotes = annotationsBySha.get(c.sha) ?? []}
      <!-- Commit Header -->
      <div class="px-4 py-3 border-b border-border-subtle bg-surface-1 space-y-2 shrink-0">
        <div class="flex items-start justify-between gap-3">
          <div class="min-w-0">
            <h3 class="text-sm font-semibold text-text-1 leading-snug">{c.subject}</h3>
            {#if c.body}
              <p class="text-xs text-text-2 mt-1 whitespace-pre-wrap line-clamp-3">{c.body}</p>
            {/if}
          </div>
          <div class="flex items-center gap-1 shrink-0 relative">
            <button
              onclick={() => runQuickAction('branch', c.sha)}
              title="Create branch here"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <GitBranch class="w-3.5 h-3.5" />
            </button>
            <button
              onclick={() => runQuickAction('tag', c.sha)}
              title="Create tag here"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <Tag class="w-3.5 h-3.5" />
            </button>
            {#if onCompareRef}
              <button
                onclick={() => onCompareRef(c.sha, 'HEAD')}
                title="Compare this commit against HEAD"
                class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-accent transition-colors"
              >
                <GitCompareArrows class="w-3.5 h-3.5" />
              </button>
            {/if}
            <button
              onclick={() => exportCommitPatch(c.sha)}
              title="Export commit as .patch"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <Download class="w-3.5 h-3.5" />
            </button>
            <button
              onclick={() => runQuickAction('cherry-pick', c.sha)}
              title="Cherry-pick commit"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <GitMerge class="w-3.5 h-3.5" />
            </button>
            <button
              onclick={() => runQuickAction('revert', c.sha)}
              title="Revert commit"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <RotateCcw class="w-3.5 h-3.5" />
            </button>
            <button
              onclick={() => {
                const idx = commits.findIndex((x) => x.sha === c.sha);
                if (idx >= 0) onOpenRebase(c.parents[0] ?? c.sha, commits.slice(0, idx + 1));
              }}
              title="Interactive Rebase from this commit"
              class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1 transition-colors"
            >
              <Layers class="w-3.5 h-3.5" />
            </button>
            <button
              onclick={() => (showAiMenu = !showAiMenu)}
              disabled={aiReviewing}
              class="px-2.5 py-1.5 rounded-lg bg-accent-2/15 text-accent-2 hover:bg-accent-2/25 text-xs font-medium flex items-center gap-1.5 transition-colors"
            >
              {#if aiReviewing}
                <Loader2 class="w-3.5 h-3.5 animate-spin" /> Reviewing...
              {:else}
                <Sparkles class="w-3.5 h-3.5" /> AI Review
              {/if}
            </button>

            {#if showAiMenu}
              <div class="absolute right-0 top-10 z-30 w-72 rounded-xl bg-surface-1 border border-border-strong shadow-2xl p-3 space-y-2.5">
                <div class="text-xs font-semibold text-text-1">Run AI Commit Review</div>
                <select bind:value={aiProvider} class="w-full px-2.5 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs text-text-1">
                  <option value="ollama">Local Ollama</option>
                  <option value="open_ai_compatible">OpenAI-Compatible API</option>
                  <option value="gemini">Google Gemini API</option>
                  <option value="anthropic">Anthropic Claude API</option>
                  <option value="cli_agent">Local CLI Agent (claude/gemini/codex)</option>
                </select>
                {#if aiProvider === 'cli_agent'}
                  <div class="flex items-center gap-1">
                    <input
                      bind:value={aiCliCmd}
                      placeholder="CLI command (e.g. claude or python)"
                      class="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono"
                    />
                    <button
                      type="button"
                      onclick={() => (aiCliPickerOpen = true)}
                      title="Browse CLI binary"
                      class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong shrink-0"
                    >
                      <FolderSearch class="w-3.5 h-3.5 text-accent" />
                    </button>
                  </div>
                {:else}
                  <input
                    bind:value={aiModel}
                    placeholder="Model (e.g. llama3.2, gpt-4o-mini)"
                    class="w-full px-2.5 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono"
                  />
                {/if}
                <button
                  onclick={() => triggerAiReview(c.sha)}
                  class="w-full py-1.5 rounded-lg bg-accent-2 text-white font-semibold text-xs hover:brightness-110"
                >
                  Run AI Agent on {c.short_sha}
                </button>
              </div>
            {/if}
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-3 text-[11px] text-text-2">
          <span><strong class="text-text-1">{c.author_name}</strong> &lt;{c.author_email}&gt;</span>
          <button
            onclick={() => {
              navigator.clipboard.writeText(c.sha);
              onToast(`Copied ${c.short_sha}`, 'info');
            }}
            class="font-mono text-accent hover:underline inline-flex items-center gap-1"
          >
            {c.short_sha} <Copy class="w-3 h-3" />
          </button>
          <span>{new Date(c.author_time * 1000).toLocaleString()}</span>
          <span class="text-ok font-mono tabular-nums">+{detail.stats.additions}</span>
          <span class="text-err font-mono tabular-nums">-{detail.stats.deletions}</span>
          <span class="tabular-nums">{detail.files.length} file(s)</span>
        </div>

        {#if commitNotes.length > 0}
          <div class="space-y-1.5 pt-1">
            {#each commitNotes as note}
              <details class="rounded-xl bg-accent-2/8 border border-accent-2/25 px-3 py-2 text-xs">
                <summary class="cursor-pointer flex items-center justify-between font-medium text-accent-2">
                  <span class="flex items-center gap-1.5"><Bot class="w-3.5 h-3.5" /> {note.agent_name} · {note.summary}</span>
                  <span class="uppercase text-[10px] px-1.5 py-0.5 rounded bg-surface-2">{note.severity}</span>
                </summary>
                <pre class="mt-2 whitespace-pre-wrap font-sans text-text-1 text-xs leading-relaxed">{note.content_markdown}</pre>
              </details>
            {/each}
          </div>
        {/if}
      </div>

      <!-- Changed files list + Draggable SplitHandle + Comparator -->
      <div class="flex-1 flex overflow-hidden">
        <div
          style="width: {filesPaneWidth}px;"
          class="shrink-0 bg-surface-1/60 overflow-y-auto"
        >
          <div class="px-3 py-2 text-[10px] font-semibold uppercase tracking-wider text-text-3 border-b border-border-subtle">
            Changed Files ({detail.files.length})
          </div>
          {#each detail.files as f}
            <div
              class="group flex items-center border-b border-border-subtle/40 transition-colors {selectedFile?.path === f.path
                ? 'bg-accent/15 text-accent'
                : 'text-text-2 hover:bg-surface-2 hover:text-text-1'}"
            >
              <button
                type="button"
                onclick={() => (selectedFile = { path: f.path, old_path: f.old_path })}
                class="flex-1 min-w-0 text-left px-3 py-2 flex items-center gap-2 text-xs"
              >
                <span
                  class="w-4 text-center font-mono text-[10px] font-bold shrink-0 {f.status === 'added'
                    ? 'text-ok'
                    : f.status === 'deleted'
                      ? 'text-err'
                      : 'text-warn'}"
                >
                  {f.status[0].toUpperCase()}
                </span>
                <span class="truncate flex-1 font-mono text-[11px]" title={f.path}>{f.path}</span>
              </button>
              {#if onOpenFileHistory}
                <button
                  type="button"
                  onclick={() => onOpenFileHistory(f.path)}
                  title="File history time-travel"
                  class="opacity-0 group-hover:opacity-100 p-1.5 mr-1 rounded hover:bg-surface-3 text-text-3 hover:text-accent transition-opacity shrink-0"
                >
                  <History class="w-3 h-3" />
                </button>
              {/if}
              <ChevronRight class="w-3 h-3 mr-2 opacity-40 shrink-0" />
            </div>
          {/each}
        </div>

        <SplitHandle
          size={filesPaneWidth}
          min={150}
          max={480}
          defaultSize={235}
          onResize={setFilesPaneWidth}
          label="Resize changed files list and comparator pane"
        />

        <div class="flex-1 min-w-0 overflow-hidden">
          {#if selectedFile}
            <ComparatorHost
              {repo}
              path={selectedFile.path}
              oldPath={selectedFile.old_path}
              oldRef={c.parents[0] ?? 'EMPTY'}
              newRef={c.sha}
              {onOpenFileHistory}
            />
          {:else}
            <div class="flex items-center justify-center h-full text-xs text-text-3">
              Select a changed file to inspect diff
            </div>
          {/if}
        </div>
      </div>
    {:else}
      <div class="flex items-center justify-center h-full text-xs text-text-3">
        Select a commit to view details
      </div>
    {/if}
  </div>
</div>

<!-- Right-Click Commit Context Menu -->
{#if ctxMenu}
  {@const mc = ctxMenu.commit}
  <div
    role="menu"
    style="left: {ctxMenu.x}px; top: {ctxMenu.y}px;"
    class="fixed z-50 w-56 rounded-xl bg-surface-1/98 wit-glass border border-border-strong shadow-2xl py-1.5 text-xs text-text-1"
  >
    <div class="px-3 py-1 border-b border-border-subtle mb-1">
      <div class="font-mono text-[10px] text-accent font-semibold">{mc.short_sha}</div>
      <div class="text-[11px] text-text-2 truncate">{mc.subject}</div>
    </div>

    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('checkout', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <CheckCircle2 class="w-3.5 h-3.5 text-ok" /> Checkout Commit
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('branch', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <GitBranch class="w-3.5 h-3.5 text-accent" /> Create Branch Here…
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('tag', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <Tag class="w-3.5 h-3.5 text-warn" /> Create Tag Here…
    </button>

    {#if onCompareRef}
      <button
        role="menuitem"
        type="button"
        onclick={() => {
          ctxMenu = null;
          onCompareRef(mc.sha, 'HEAD');
        }}
        class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
      >
        <GitCompareArrows class="w-3.5 h-3.5 text-accent-2" /> Compare vs HEAD
      </button>
    {/if}

    <div class="my-1 border-t border-border-subtle"></div>

    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('cherry-pick', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <GitMerge class="w-3.5 h-3.5 text-text-2" /> Cherry-Pick
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('revert', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <RotateCcw class="w-3.5 h-3.5 text-text-2" /> Revert Commit
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => {
        ctxMenu = null;
        const idx = commits.findIndex((x) => x.sha === mc.sha);
        if (idx >= 0) onOpenRebase(mc.parents[0] ?? mc.sha, commits.slice(0, idx + 1));
      }}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <Layers class="w-3.5 h-3.5 text-text-2" /> Interactive Rebase…
    </button>

    <div class="my-1 border-t border-border-subtle"></div>

    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('reset-soft', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2 text-warn"
    >
      <AlertTriangle class="w-3.5 h-3.5" /> Reset Soft to Here
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('reset-mixed', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2 text-warn"
    >
      <AlertTriangle class="w-3.5 h-3.5" /> Reset Mixed to Here
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => runQuickAction('reset-hard', mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-red-500/15 flex items-center gap-2 text-err"
    >
      <AlertTriangle class="w-3.5 h-3.5" /> Reset Hard to Here
    </button>

    <div class="my-1 border-t border-border-subtle"></div>

    <button
      role="menuitem"
      type="button"
      onclick={() => exportCommitPatch(mc.sha)}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <Download class="w-3.5 h-3.5 text-text-2" /> Export as .patch
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => {
        ctxMenu = null;
        navigator.clipboard.writeText(mc.sha);
        onToast(`Copied SHA ${mc.short_sha}`, 'info');
      }}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <Copy class="w-3.5 h-3.5 text-text-2" /> Copy Full SHA
    </button>
    <button
      role="menuitem"
      type="button"
      onclick={() => {
        ctxMenu = null;
        navigator.clipboard.writeText(mc.subject);
        onToast('Copied commit subject', 'info');
      }}
      class="w-full px-3 py-1.5 text-left hover:bg-surface-2 flex items-center gap-2"
    >
      <Copy class="w-3.5 h-3.5 text-text-2" /> Copy Subject
    </button>
  </div>
{/if}

<InputActionModal
  open={inputModal.open}
  title={inputModal.title}
  label={inputModal.label}
  placeholder={inputModal.placeholder}
  confirmLabel={inputModal.confirmLabel}
  onClose={() => (inputModal = { ...inputModal, open: false })}
  onConfirm={handleInputConfirm}
/>

<FileBrowserModal
  open={aiCliPickerOpen}
  mode="file"
  title="Select AI CLI Agent Executable"
  initialPath={aiCliCmd}
  onClose={() => (aiCliPickerOpen = false)}
  onSelect={(p) => (aiCliCmd = p)}
/>
