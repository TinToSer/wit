<script lang="ts">
  import {
    GitCompareArrows,
    ArrowLeftRight,
    Download,
    Copy,
    ChevronRight,
    Loader2,
    GitCommitHorizontal,
    History,
  } from 'lucide-svelte';
  import { api } from '../api';
  import ComparatorHost from './ComparatorHost.svelte';
  import SplitHandle from './SplitHandle.svelte';
  import type { BranchInfo, RefComparison, TagInfo } from '../types';

  interface Props {
    repo: string;
    branches: BranchInfo[];
    initialBase?: string;
    initialHead?: string;
    onOpenFileHistory: (path: string) => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { repo, branches, initialBase = 'HEAD~1', initialHead = 'HEAD', onOpenFileHistory, onToast }: Props = $props();

  let tags = $state<TagInfo[]>([]);
  let baseRef = $state('HEAD~1');
  let headRef = $state('HEAD');
  let comparison = $state<RefComparison | null>(null);
  let selectedFile = $state<{ path: string; old_path: string | null } | null>(null);
  let loading = $state(false);
  let showCommits = $state(false);
  let sidebarWidth = $state(Number(localStorage.getItem('wit.compare.sidebarWidth')) || 300);

  function setSidebarWidth(w: number) {
    sidebarWidth = w;
    try { localStorage.setItem('wit.compare.sidebarWidth', String(w)); } catch {}
  }

  let refSuggestions = $derived([
    'HEAD',
    'HEAD~1',
    'HEAD~5',
    ...branches.map((b) => b.name),
    ...tags.map((t) => t.name),
  ]);

  $effect(() => {
    baseRef = initialBase || 'HEAD~1';
    headRef = initialHead || 'HEAD';
  });

  $effect(() => {
    if (!repo) return;
    api.tags(repo).then((t) => (tags = t)).catch(() => {});
  });

  async function runCompare() {
    if (!repo || !baseRef.trim() || !headRef.trim()) return;
    loading = true;
    selectedFile = null;
    try {
      const res = await api.compareRefs(repo, baseRef.trim(), headRef.trim());
      comparison = res;
      if (res.files.length > 0) {
        selectedFile = { path: res.files[0].path, old_path: res.files[0].old_path };
      }
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void repo;
    void initialBase;
    void initialHead;
    runCompare();
  });

  function swapRefs() {
    const tmp = baseRef;
    baseRef = headRef;
    headRef = tmp;
    runCompare();
  }

  async function exportPatch(download: boolean) {
    try {
      const { patch } = await api.exportPatch(repo, headRef.trim(), baseRef.trim());
      if (download) {
        const blob = new Blob([patch], { type: 'text/plain;charset=utf-8' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = `wit-${baseRef.replace(/[^a-zA-Z0-9_-]/g, '_')}-to-${headRef.replace(/[^a-zA-Z0-9_-]/g, '_')}.patch`;
        a.click();
        URL.revokeObjectURL(url);
        onToast('Downloaded .patch file', 'ok');
      } else {
        await navigator.clipboard.writeText(patch);
        onToast('Copied unified patch to clipboard', 'ok');
      }
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }
</script>

<div class="flex flex-col h-full bg-surface-0 overflow-hidden">
  <!-- Top Compare Bar -->
  <div class="px-4 py-2.5 border-b border-border-subtle bg-surface-1 flex flex-wrap items-center justify-between gap-2 shrink-0">
    <div class="flex flex-wrap items-center gap-2">
      <div class="flex items-center gap-1.5 text-xs font-semibold text-text-1 pr-1">
        <GitCompareArrows class="w-4 h-4 text-accent" />
        <span>Compare</span>
      </div>

      <input
        list="wit-ref-list"
        bind:value={baseRef}
        onkeydown={(e) => e.key === 'Enter' && runCompare()}
        placeholder="Base ref (e.g. main, HEAD~1)"
        class="w-44 px-2.5 py-1.5 rounded-xl bg-surface-0 border border-border-strong font-mono text-xs text-text-1"
      />
      <button
        type="button"
        onclick={swapRefs}
        title="Swap base and head"
        class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1"
      >
        <ArrowLeftRight class="w-3.5 h-3.5" />
      </button>
      <input
        list="wit-ref-list"
        bind:value={headRef}
        onkeydown={(e) => e.key === 'Enter' && runCompare()}
        placeholder="Head ref (e.g. HEAD, feature/x)"
        class="w-44 px-2.5 py-1.5 rounded-xl bg-surface-0 border border-border-strong font-mono text-xs text-text-1"
      />
      <datalist id="wit-ref-list">
        {#each refSuggestions as r}
          <option value={r}></option>
        {/each}
      </datalist>

      <button
        type="button"
        onclick={runCompare}
        disabled={loading}
        class="px-3.5 py-1.5 rounded-xl bg-accent text-on-accent font-semibold text-xs hover:brightness-110 flex items-center gap-1.5"
      >
        {#if loading}<Loader2 class="w-3.5 h-3.5 animate-spin" />{/if}
        Compare
      </button>
    </div>

    {#if comparison}
      <div class="flex items-center gap-2 text-xs">
        <button
          type="button"
          onclick={() => (showCommits = !showCommits)}
          class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-1 font-mono tabular-nums flex items-center gap-1.5"
        >
          <GitCommitHorizontal class="w-3.5 h-3.5 text-accent" />
          +{comparison.ahead_commits.length} ahead · -{comparison.behind_commits.length} behind
        </button>
        <span class="font-mono tabular-nums text-ok">+{comparison.stats.additions}</span>
        <span class="font-mono tabular-nums text-err">-{comparison.stats.deletions}</span>
        <button
          type="button"
          onclick={() => exportPatch(false)}
          title="Copy unified .patch to clipboard"
          class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-2 hover:text-text-1"
        >
          <Copy class="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onclick={() => exportPatch(true)}
          title="Download .patch file"
          class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-1 flex items-center gap-1"
        >
          <Download class="w-3.5 h-3.5 text-accent" /> .patch
        </button>
      </div>
    {/if}
  </div>

  <!-- Optional Ahead/Behind Commit Drawer -->
  {#if showCommits && comparison}
    <div class="max-h-44 overflow-y-auto border-b border-border-subtle bg-surface-1/70 px-4 py-2.5 space-y-1.5 shrink-0">
      <div class="text-[10px] font-bold uppercase tracking-wider text-text-3">
        Commits in {comparison.head} not in {comparison.base} ({comparison.ahead_commits.length})
      </div>
      {#each comparison.ahead_commits as c}
        <div class="flex items-center gap-2 text-xs">
          <span class="font-mono text-accent">{c.short_sha}</span>
          <span class="text-text-1 truncate flex-1">{c.subject}</span>
          <span class="text-text-3 text-[11px]">{c.author_name}</span>
        </div>
      {:else}
        <div class="text-xs text-text-3">No commits ahead.</div>
      {/each}
    </div>
  {/if}

  <!-- Main Resizable Files + Full Comparator Plugin Host -->
  <div class="flex-1 flex overflow-hidden">
    <div style="width: {sidebarWidth}px;" class="shrink-0 bg-surface-1/70 overflow-y-auto">
      <div class="px-3 py-2 text-[10px] font-bold uppercase tracking-wider text-text-3 border-b border-border-subtle">
        Changed Files ({comparison?.files.length ?? 0})
      </div>
      {#each comparison?.files ?? [] as f}
        <div
          class="group flex items-center gap-1 border-b border-border-subtle/40 px-2 py-1.5 transition-colors {selectedFile?.path === f.path
            ? 'bg-accent/14 text-accent'
            : 'text-text-2 hover:bg-surface-2 hover:text-text-1'}"
        >
          <button
            type="button"
            onclick={() => (selectedFile = { path: f.path, old_path: f.old_path })}
            class="flex-1 min-w-0 text-left flex items-center gap-2 text-xs"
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
            <span class="truncate font-mono text-[11px]" title={f.path}>{f.path}</span>
          </button>
          <button
            type="button"
            onclick={() => onOpenFileHistory(f.path)}
            title="View file history"
            class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-text-2 hover:text-accent shrink-0"
          >
            <History class="w-3 h-3" />
          </button>
          <ChevronRight class="w-3 h-3 opacity-35 shrink-0" />
        </div>
      {:else}
        <div class="p-6 text-center text-xs text-text-3">
          {loading ? 'Comparing refs...' : 'No file differences between these two refs.'}
        </div>
      {/each}
    </div>

    <SplitHandle
      size={sidebarWidth}
      min={180}
      max={520}
      defaultSize={300}
      onResize={setSidebarWidth}
      label="Resize compare file list and diff pane"
    />

    <div class="flex-1 min-w-0 overflow-hidden">
      {#if selectedFile && comparison}
        <ComparatorHost
          {repo}
          path={selectedFile.path}
          oldPath={selectedFile.old_path}
          oldRef={comparison.base}
          newRef={comparison.head}
          {onOpenFileHistory}
        />
      {:else}
        <div class="flex items-center justify-center h-full text-xs text-text-3">
          Select any changed file to compare with full Comparator Plugin support
        </div>
      {/if}
    </div>
  </div>
</div>
