<script lang="ts">
  import {
    GitBranch,
    Tag,
    Archive,
    FolderGit2,
    History,
    FolderTree,
    Search,
    Bug,
    Plus,
    Trash2,
    GitMerge,
    Check,
    RotateCcw,
    FileText,
    Folder,
    ArrowLeft,
    Boxes,
    FolderSearch,
  } from 'lucide-svelte';
  import { api } from '../api';
  import { tokenizeLine, syntaxClass } from '../highlight';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import type {
    BisectState,
    BlameLine,
    BranchInfo,
    ReflogEntry,
    SearchHit,
    StashEntry,
    SubmoduleInfo,
    TagInfo,
    TreeEntry,
    WorktreeInfo,
  } from '../types';

  interface Props {
    repo: string;
    branches: BranchInfo[];
    refreshSeq: number;
    onRepoMutated: () => void;
    onOpenFileHistory?: (path: string) => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { repo, branches, refreshSeq, onRepoMutated, onOpenFileHistory, onToast }: Props = $props();

  type SubTab = 'branches' | 'tags' | 'stashes' | 'worktrees' | 'reflog' | 'tree' | 'search';
  let tab = $state<SubTab>('branches');

  let tags = $state<TagInfo[]>([]);
  let stashes = $state<StashEntry[]>([]);
  let worktrees = $state<WorktreeInfo[]>([]);
  let submodules = $state<SubmoduleInfo[]>([]);
  let reflog = $state<ReflogEntry[]>([]);
  let bisect = $state<BisectState | null>(null);

  // Tree & Blame
  let treePath = $state('');
  let treeEntries = $state<TreeEntry[]>([]);
  let blameFile = $state<string | null>(null);
  let blameLines = $state<BlameLine[]>([]);

  // Search & Bisect inputs
  let searchQuery = $state('');
  let searchHits = $state<SearchHit[]>([]);
  let bisectBad = $state('HEAD');
  let bisectGood = $state('');

  // Quick creation forms
  let newBranchName = $state('');
  let newTagName = $state('');
  let newTagMsg = $state('');
  let newWorktreeDest = $state('');
  let newWorktreeBranch = $state('');
  let worktreeBrowserOpen = $state(false);

  async function loadTabData() {
    if (!repo) return;
    try {
      if (tab === 'tags') tags = await api.tags(repo);
      else if (tab === 'stashes') stashes = await api.stashes(repo);
      else if (tab === 'worktrees') {
        [worktrees, submodules] = await Promise.all([api.worktrees(repo), api.submodules(repo)]);
      } else if (tab === 'reflog') reflog = await api.reflog(repo, 120);
      else if (tab === 'tree') treeEntries = await api.listTree(repo, 'HEAD', treePath);
      else if (tab === 'search') bisect = await api.bisectStatus(repo);
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  $effect(() => {
    void repo;
    void tab;
    void refreshSeq;
    loadTabData();
  });

  async function openTreeEntry(entry: TreeEntry) {
    if (entry.kind === 'tree') {
      treePath = entry.path;
      blameFile = null;
      treeEntries = await api.listTree(repo, 'HEAD', treePath);
    } else if (entry.kind === 'blob') {
      blameFile = entry.path;
      try {
        blameLines = await api.blame(repo, entry.path, 'HEAD');
      } catch (e: unknown) {
        onToast(e instanceof Error ? e.message : String(e), 'err');
      }
    }
  }

  function treeUp() {
    const parts = treePath.split('/').filter(Boolean);
    parts.pop();
    treePath = parts.join('/');
    blameFile = null;
    loadTabData();
  }

  async function runSearch() {
    if (!searchQuery.trim()) return;
    try {
      searchHits = await api.searchRepo(repo, searchQuery.trim());
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }
</script>

<div class="flex flex-col h-full bg-surface-0 overflow-hidden">
  <!-- Sub-navigation Tabs -->
  <div class="flex items-center gap-1 px-4 py-2 border-b border-border-subtle bg-surface-1 overflow-x-auto shrink-0">
    {#each [
      { id: 'branches' as SubTab, label: 'Branches', Icon: GitBranch },
      { id: 'tags' as SubTab, label: 'Tags', Icon: Tag },
      { id: 'stashes' as SubTab, label: 'Stashes', Icon: Archive },
      { id: 'worktrees' as SubTab, label: 'Worktrees & Submodules', Icon: FolderGit2 },
      { id: 'reflog' as SubTab, label: 'Reflog (Time Travel)', Icon: History },
      { id: 'tree' as SubTab, label: 'Tree & Blame', Icon: FolderTree },
      { id: 'search' as SubTab, label: 'Search & Bisect', Icon: Search },
    ] as item}
      <button
        onclick={() => (tab = item.id)}
        class="px-3 py-1.5 rounded-xl text-xs font-medium flex items-center gap-1.5 transition-all shrink-0 {tab === item.id
          ? 'bg-accent/15 text-accent border border-accent/30'
          : 'text-text-2 hover:text-text-1 hover:bg-surface-2 border border-transparent'}"
      >
        <item.Icon class="w-3.5 h-3.5" />
        <span>{item.label}</span>
      </button>
    {/each}
  </div>

  <!-- Tab Body -->
  <div class="flex-1 overflow-y-auto p-5">
    {#if tab === 'branches'}
      <div class="max-w-4xl mx-auto space-y-4">
        <div class="flex items-center gap-2">
          <input
            bind:value={newBranchName}
            placeholder="New branch name (e.g. feat/fast-diff)"
            class="flex-1 px-3.5 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs font-mono text-text-1"
          />
          <button
            onclick={async () => {
              if (!newBranchName.trim()) return;
              try {
                await api.createBranch(repo, newBranchName.trim(), undefined, true);
                newBranchName = '';
                onToast('Branch created & checked out', 'ok');
                onRepoMutated();
              } catch (e: unknown) {
                onToast(e instanceof Error ? e.message : String(e), 'err');
              }
            }}
            class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5 hover:brightness-110 transition-all"
          >
            <Plus class="w-3.5 h-3.5" /> Create Branch
          </button>
        </div>

        <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card divide-y divide-border-subtle overflow-hidden">
          {#each branches as b}
            <div class="flex items-center justify-between gap-3 px-4 py-3 hover:bg-surface-2/60 transition-colors">
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="font-mono text-xs font-semibold {b.is_head ? 'text-accent' : 'text-text-1'}">
                    {b.name}
                  </span>
                  {#if b.is_head}
                    <span class="px-1.5 py-0.5 rounded bg-accent text-on-accent text-[10px] font-bold">HEAD</span>
                  {/if}
                  {#if b.is_remote}
                    <span class="px-1.5 py-0.5 rounded bg-accent-2/15 text-accent-2 text-[10px]">remote</span>
                  {/if}
                  {#if b.ahead > 0 || b.behind > 0}
                    <span class="font-mono text-[11px] text-text-2">↑{b.ahead} ↓{b.behind}</span>
                  {/if}
                </div>
                <p class="text-[11px] text-text-3 truncate mt-0.5">{b.last_commit_subject}</p>
              </div>

              <div class="flex items-center gap-1.5 shrink-0">
                {#if !b.is_head}
                  <button
                    onclick={async () => {
                      try {
                        await api.checkout(repo, b.name);
                        onToast(`Switched to ${b.name}`, 'ok');
                        onRepoMutated();
                      } catch (e: unknown) {
                        onToast(e instanceof Error ? e.message : String(e), 'err');
                      }
                    }}
                    class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-1 flex items-center gap-1"
                  >
                    <Check class="w-3 h-3" /> Checkout
                  </button>
                  <button
                    onclick={async () => {
                      try {
                        await api.merge(repo, b.name, 'no-ff');
                        onToast(`Merged ${b.name}`, 'ok');
                        onRepoMutated();
                      } catch (e: unknown) {
                        onToast(e instanceof Error ? e.message : String(e), 'err');
                      }
                    }}
                    class="px-2.5 py-1 rounded-lg bg-accent-2/15 text-accent-2 hover:bg-accent-2/25 text-xs flex items-center gap-1"
                  >
                    <GitMerge class="w-3 h-3" /> Merge
                  </button>
                {/if}
                {#if !b.is_head && !b.is_remote}
                  <button
                    onclick={async () => {
                      if (!confirm(`Delete branch "${b.name}"?`)) return;
                      try {
                        await api.deleteBranch(repo, b.name, false);
                        onToast(`Deleted ${b.name}`, 'info');
                        onRepoMutated();
                      } catch (e: unknown) {
                        onToast(e instanceof Error ? e.message : String(e), 'err');
                      }
                    }}
                    class="p-1.5 rounded-lg text-red-400 hover:bg-red-500/15"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </div>

    {:else if tab === 'tags'}
      <div class="max-w-3xl mx-auto space-y-4">
        <div class="grid grid-cols-3 gap-2">
          <input bind:value={newTagName} placeholder="Tag (e.g. v1.0.0)" class="px-3 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs font-mono" />
          <input bind:value={newTagMsg} placeholder="Optional annotation message" class="px-3 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs" />
          <button
            onclick={async () => {
              if (!newTagName.trim()) return;
              try {
                await api.createTag(repo, newTagName.trim(), 'HEAD', newTagMsg.trim() || undefined);
                newTagName = '';
                newTagMsg = '';
                onToast('Tag created', 'ok');
                loadTabData();
                onRepoMutated();
              } catch (e: unknown) {
                onToast(e instanceof Error ? e.message : String(e), 'err');
              }
            }}
            class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs"
          >
            Create Tag on HEAD
          </button>
        </div>
        <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card divide-y divide-border-subtle">
          {#each tags as t}
            <div class="flex items-center justify-between px-4 py-3">
              <div>
                <span class="font-mono text-xs font-semibold text-warn">{t.name}</span>
                <span class="ml-2 font-mono text-[11px] text-text-3">{t.target_sha.slice(0, 7)}</span>
                {#if t.message}<p class="text-[11px] text-text-2 mt-0.5">{t.message}</p>{/if}
              </div>
              <button
                onclick={async () => {
                  await api.deleteTag(repo, t.name);
                  onToast(`Deleted tag ${t.name}`, 'info');
                  loadTabData();
                  onRepoMutated();
                }}
                class="p-1.5 rounded-lg text-err hover:bg-red-500/15"
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
          {:else}
            <div class="p-8 text-center text-xs text-text-3">No tags yet.</div>
          {/each}
        </div>
      </div>

    {:else if tab === 'stashes'}
      <div class="max-w-3xl mx-auto space-y-3">
        <div class="rounded-2xl border border-border-subtle bg-surface-1 divide-y divide-border-subtle">
          {#each stashes as s}
            <div class="flex items-center justify-between px-4 py-3">
              <div>
                <span class="font-mono text-xs font-semibold text-accent">{s.ref_name}</span>
                <span class="ml-2 text-xs text-text-1">{s.message}</span>
              </div>
              <div class="flex items-center gap-1.5">
                {#each ['apply', 'pop', 'drop'] as act}
                  <button
                    onclick={async () => {
                      await api.stashAction(repo, act as 'apply' | 'pop' | 'drop', s.index);
                      onToast(`Stash ${act} completed`, 'ok');
                      loadTabData();
                      onRepoMutated();
                    }}
                    class="px-2.5 py-1 rounded-lg text-xs capitalize {act === 'drop'
                      ? 'bg-red-500/15 text-red-400 hover:bg-red-500/25'
                      : 'bg-surface-2 text-text-1 hover:bg-surface-3'}"
                  >
                    {act}
                  </button>
                {/each}
              </div>
            </div>
          {:else}
            <div class="p-8 text-center text-xs text-text-3">No stashes saved.</div>
          {/each}
        </div>
      </div>

    {:else if tab === 'worktrees'}
      <div class="max-w-4xl mx-auto space-y-6">
        <div class="space-y-3">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-2">Linked Worktrees</h3>
          <div class="grid grid-cols-1 md:grid-cols-3 gap-2">
            <div class="flex items-center gap-1.5">
              <input bind:value={newWorktreeDest} placeholder="Destination folder path" class="flex-1 min-w-0 px-3 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs font-mono" />
              <button
                type="button"
                onclick={() => (worktreeBrowserOpen = true)}
                title="Browse destination folder"
                class="px-2.5 py-2 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs text-text-1 flex items-center gap-1 shrink-0"
              >
                <FolderSearch class="w-3.5 h-3.5 text-accent" />
              </button>
            </div>
            <input bind:value={newWorktreeBranch} placeholder="New branch name (optional)" class="px-3 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs font-mono" />
            <button
              onclick={async () => {
                if (!newWorktreeDest.trim()) return;
                try {
                  await api.worktreeAdd(repo, newWorktreeDest.trim(), undefined, newWorktreeBranch.trim() || undefined);
                  newWorktreeDest = '';
                  newWorktreeBranch = '';
                  onToast('Worktree added', 'ok');
                  loadTabData();
                } catch (e: unknown) {
                  onToast(e instanceof Error ? e.message : String(e), 'err');
                }
              }}
              class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs"
            >
              Add Worktree
            </button>
          </div>
          <div class="rounded-2xl border border-border-subtle bg-surface-1 divide-y divide-border-subtle">
            {#each worktrees as wt}
              <div class="flex items-center justify-between px-4 py-3">
                <div>
                  <div class="font-mono text-xs text-text-1">{wt.path}</div>
                  <div class="text-[11px] text-text-3 font-mono">{wt.branch ?? 'detached'} · {wt.head_sha.slice(0, 7)}</div>
                </div>
                {#if !wt.is_main}
                  <button
                    onclick={async () => {
                      await api.worktreeRemove(repo, wt.path, false);
                      onToast('Worktree removed', 'info');
                      loadTabData();
                    }}
                    class="px-2.5 py-1 rounded-lg bg-red-500/15 text-red-400 text-xs"
                  >
                    Remove
                  </button>
                {:else}
                  <span class="text-[10px] px-2 py-0.5 rounded bg-accent/15 text-accent">Main</span>
                {/if}
              </div>
            {/each}
          </div>
        </div>

        <div class="space-y-3">
          <div class="flex items-center justify-between">
            <h3 class="text-xs font-semibold uppercase tracking-wider text-text-2 flex items-center gap-1.5">
              <Boxes class="w-4 h-4" /> Submodules ({submodules.length})
            </h3>
            <button
              onclick={async () => {
                await api.submoduleUpdate(repo);
                onToast('Submodules initialized & updated', 'ok');
                loadTabData();
              }}
              class="px-3 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-1"
            >
              Init & Update Recursive
            </button>
          </div>
          <div class="rounded-2xl border border-border-subtle bg-surface-1 divide-y divide-border-subtle">
            {#each submodules as sm}
              <div class="flex items-center justify-between px-4 py-2.5 text-xs font-mono">
                <span>{sm.path}</span>
                <span class="text-text-3">{sm.sha.slice(0, 7)} · {sm.status}</span>
              </div>
            {:else}
              <div class="p-6 text-center text-xs text-text-3">No submodules configured in this repository.</div>
            {/each}
          </div>
        </div>
      </div>

    {:else if tab === 'reflog'}
      <div class="max-w-4xl mx-auto rounded-2xl border border-border-subtle bg-surface-1 divide-y divide-border-subtle overflow-hidden">
        {#each reflog as r}
          <div class="flex items-center justify-between gap-3 px-4 py-2.5 hover:bg-surface-2/60">
            <div class="min-w-0 flex items-center gap-3">
              <span class="font-mono text-xs text-accent w-20 shrink-0">{r.selector}</span>
              <span class="font-mono text-[11px] text-text-3 w-16 shrink-0">{r.short_sha}</span>
              <span class="px-1.5 py-0.5 rounded bg-surface-2 text-[10px] text-accent-2 shrink-0">{r.action}</span>
              <span class="text-xs text-text-1 truncate">{r.message}</span>
            </div>
            <button
              onclick={async () => {
                if (!confirm(`Reset current branch (--mixed) to ${r.selector} (${r.short_sha})?`)) return;
                await api.reset(repo, r.sha, 'mixed');
                onToast(`Time-traveled to ${r.selector}`, 'ok');
                onRepoMutated();
              }}
              class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-1 flex items-center gap-1 shrink-0"
            >
              <RotateCcw class="w-3 h-3" /> Restore
            </button>
          </div>
        {/each}
      </div>

    {:else if tab === 'tree'}
      <div class="max-w-5xl mx-auto space-y-3">
        <div class="flex items-center justify-between bg-surface-1 border border-border-subtle rounded-xl px-4 py-2">
          <div class="flex items-center gap-2 font-mono text-xs text-text-1">
            {#if treePath || blameFile}
              <button onclick={blameFile ? () => (blameFile = null) : treeUp} class="p-1 rounded hover:bg-surface-2 text-accent">
                <ArrowLeft class="w-4 h-4" />
              </button>
            {/if}
            <span>HEAD:/{blameFile || treePath}</span>
          </div>
          <div class="flex items-center gap-2">
            {#if blameFile && onOpenFileHistory}
              <button
                type="button"
                onclick={() => onOpenFileHistory(blameFile!)}
                class="px-2.5 py-1 rounded-lg bg-accent/15 text-accent hover:bg-accent/25 text-[11px] font-semibold flex items-center gap-1"
              >
                <History class="w-3 h-3" /> File History
              </button>
            {/if}
            <span class="text-[11px] text-text-3">Works instantaneously even on Tree-Info-Only clones</span>
          </div>
        </div>

        {#if blameFile}
          <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card overflow-auto max-h-[70vh] font-mono text-[11px]">
            {#each blameLines as bl}
              <div class="flex border-b border-border-subtle/40 hover:bg-surface-2/60">
                <span class="w-16 shrink-0 px-2 py-0.5 text-accent">{bl.short_sha}</span>
                <span class="w-32 shrink-0 px-2 py-0.5 text-text-2 truncate" title={bl.summary}>{bl.author}</span>
                <span class="w-10 shrink-0 text-right pr-2 py-0.5 text-text-3 tabular-nums border-r border-border-subtle">{bl.line_no}</span>
                <pre class="flex-1 px-3 py-0.5 m-0 whitespace-pre">{#each tokenizeLine(bl.content, blameFile) as tok}<span class={syntaxClass(tok.kind)}>{tok.text}</span>{/each}</pre>
              </div>
            {/each}
          </div>
        {:else}
          <div class="rounded-2xl border border-border-subtle bg-surface-1 divide-y divide-border-subtle overflow-hidden">
            {#each treeEntries as entry}
              <button
                onclick={() => openTreeEntry(entry)}
                class="w-full flex items-center justify-between px-4 py-2.5 hover:bg-surface-2/60 text-left text-xs transition-colors"
              >
                <div class="flex items-center gap-2.5 font-mono">
                  {#if entry.kind === 'tree'}
                    <Folder class="w-4 h-4 text-accent" />
                  {:else}
                    <FileText class="w-4 h-4 text-text-3" />
                  {/if}
                  <span class="text-text-1">{entry.name}</span>
                </div>
                <span class="font-mono text-[11px] text-text-3">
                  {entry.size !== null ? `${entry.size.toLocaleString()} B` : 'dir'}
                </span>
              </button>
            {/each}
          </div>
        {/if}
      </div>

    {:else if tab === 'search'}
      <div class="max-w-4xl mx-auto space-y-6">
        <!-- Code & Commit Search -->
        <div class="space-y-3">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-2">Instant Code & Commit Search</h3>
          <div class="flex gap-2">
            <input
              bind:value={searchQuery}
              onkeydown={(e) => e.key === 'Enter' && runSearch()}
              placeholder="Search code lines and commit messages..."
              class="flex-1 px-3.5 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs text-text-1"
            />
            <button onclick={runSearch} class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs">
              Search
            </button>
          </div>
          {#if searchHits.length > 0}
            <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card divide-y divide-border-subtle max-h-80 overflow-y-auto">
              {#each searchHits as hit}
                <div class="px-4 py-2 text-xs flex items-center gap-3">
                  <span class="px-1.5 py-0.5 rounded text-[10px] font-semibold uppercase {hit.kind === 'code' ? 'bg-accent/15 text-accent' : 'bg-accent-2/15 text-accent-2'}">
                    {hit.kind}
                  </span>
                  <span class="font-mono text-text-2 shrink-0">
                    {hit.kind === 'code' ? `${hit.path}:${hit.line_no}` : hit.sha?.slice(0, 7)}
                  </span>
                  <span class="font-mono text-text-1 truncate">{hit.preview}</span>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <!-- Git Bisect Wizard -->
        <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card p-5 space-y-3">
          <div class="flex items-center justify-between">
            <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1 flex items-center gap-2">
              <Bug class="w-4 h-4 text-warn" /> Git Bisect Binary Search
            </h3>
            {#if bisect?.active}
              <span class="px-2 py-0.5 rounded-full bg-amber-500/20 text-warn text-[11px] font-semibold">
                Active @ {bisect.current_sha?.slice(0, 7)}
              </span>
            {/if}
          </div>

          {#if bisect?.active}
            <div class="flex items-center gap-2">
              {#each [['good', 'Mark Good', 'bg-emerald-500/15 text-ok'], ['bad', 'Mark Bad', 'bg-red-500/15 text-err'], ['skip', 'Skip', 'bg-surface-2 text-text-1'], ['reset', 'Finish / Reset', 'bg-amber-500/15 text-warn']] as [v, lbl, cls]}
                <button
                  onclick={async () => {
                    await api.bisectMark(repo, v as 'good' | 'bad' | 'skip' | 'reset');
                    onToast(`Bisect marked ${v}`, 'ok');
                    loadTabData();
                    onRepoMutated();
                  }}
                  class="px-3.5 py-1.5 rounded-xl text-xs font-semibold {cls}"
                >
                  {lbl}
                </button>
              {/each}
            </div>
          {:else}
            <div class="grid grid-cols-3 gap-2">
              <input bind:value={bisectBad} placeholder="Bad ref (e.g. HEAD)" class="px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono" />
              <input bind:value={bisectGood} placeholder="Known good SHA/tag" class="px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono" />
              <button
                onclick={async () => {
                  if (!bisectGood.trim()) return;
                  await api.bisectStart(repo, bisectBad.trim() || 'HEAD', bisectGood.trim());
                  onToast('Git bisect started', 'ok');
                  loadTabData();
                  onRepoMutated();
                }}
                class="px-4 py-2 rounded-xl bg-amber-400 text-slate-950 font-semibold text-xs"
              >
                Start Bisect
              </button>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</div>

<FileBrowserModal
  open={worktreeBrowserOpen}
  mode="dir"
  title="Choose Worktree Destination Folder"
  initialPath={newWorktreeDest || repo}
  onClose={() => (worktreeBrowserOpen = false)}
  onSelect={(p) => (newWorktreeDest = p)}
/>
