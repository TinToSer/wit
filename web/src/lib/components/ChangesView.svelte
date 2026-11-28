<script lang="ts">
  import {
    Plus,
    Minus,
    Undo2,
    Check,
    Archive,
    AlertTriangle,
    RefreshCw,
    FileEdit,
    ShieldCheck,
    Loader2,
    Sparkles,
  } from 'lucide-svelte';
  import { api } from '../api';
  import ComparatorHost from './ComparatorHost.svelte';
  import SplitHandle from './SplitHandle.svelte';
  import InputActionModal from './InputActionModal.svelte';
  import type { AiProvider, ConflictFile, RepoStatus, StatusEntry } from '../types';

  interface Props {
    repo: string;
    status: RepoStatus | null;
    onRepoMutated: () => void;
    onOpenFileHistory?: (path: string) => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { repo, status, onRepoMutated, onOpenFileHistory, onToast }: Props = $props();

  let sidebarWidth = $state(Number(localStorage.getItem('wit.changes.sidebarWidth')) || 320);
  function setSidebarWidth(w: number) {
    sidebarWidth = w;
    try { localStorage.setItem('wit.changes.sidebarWidth', String(w)); } catch {}
  }

  let selected = $state<{ entry: StatusEntry; group: 'staged' | 'unstaged' | 'untracked' | 'conflicted' } | null>(null);
  let conflictData = $state<ConflictFile | null>(null);
  let resolvedText = $state('');

  let commitMessage = $state('');
  let amend = $state(false);
  let sign = $state(false);
  let committing = $state(false);
  let drafting = $state(false);
  let draftEngine = $state<'smart_local' | AiProvider>('smart_local');
  let stashModalOpen = $state(false);

  async function draftCommitMsg() {
    drafting = true;
    try {
      const res = await api.generateCommitMessage(
        draftEngine === 'smart_local'
          ? { repo, mode: 'smart_local' }
          : { repo, mode: 'ai', provider: draftEngine }
      );
      commitMessage = res.message;
      onToast(`Drafted commit message (${res.source})`, 'ok');
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      drafting = false;
    }
  }

  $effect(() => {
    if (!status) return;
    const allEmpty =
      status.staged.length === 0 &&
      status.unstaged.length === 0 &&
      status.untracked.length === 0 &&
      status.conflicted.length === 0;
    if (allEmpty) {
      selected = null;
      return;
    }
    if (!selected) {
      if (status.conflicted.length > 0) selectItem(status.conflicted[0], 'conflicted');
      else if (status.unstaged.length > 0) selectItem(status.unstaged[0], 'unstaged');
      else if (status.staged.length > 0) selectItem(status.staged[0], 'staged');
      else if (status.untracked.length > 0) selectItem(status.untracked[0], 'untracked');
    }
  });

  async function selectItem(entry: StatusEntry, group: 'staged' | 'unstaged' | 'untracked' | 'conflicted') {
    selected = { entry, group };
    conflictData = null;
    if (group === 'conflicted') {
      try {
        const cf = await api.conflictFile(repo, entry.path);
        conflictData = cf;
        resolvedText = cf.working;
      } catch (e: unknown) {
        onToast(e instanceof Error ? e.message : String(e), 'err');
      }
    }
  }

  async function doStage(paths: string[] = []) {
    try {
      await api.stage(repo, paths);
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function doUnstage(paths: string[] = []) {
    try {
      await api.unstage(repo, paths);
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function doDiscard(path: string) {
    if (!confirm(`Discard local changes to "${path}"? This cannot be undone.`)) return;
    try {
      await api.discard(repo, [path], true);
      if (selected?.entry.path === path) selected = null;
      onToast(`Discarded ${path}`, 'info');
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function doCommit() {
    if (!commitMessage.trim()) {
      onToast('Enter a commit message first', 'err');
      return;
    }
    committing = true;
    try {
      const res = await api.commit(repo, commitMessage.trim(), amend, sign);
      commitMessage = '';
      amend = false;
      selected = null;
      onToast(`Committed ${res.sha.slice(0, 7)}`, 'ok');
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      committing = false;
    }
  }

  function doStash() {
    stashModalOpen = true;
  }

  async function confirmStash(msg: string) {
    try {
      await api.stashPush(repo, msg || undefined, true);
      selected = null;
      onToast('Changes stashed', 'ok');
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function saveConflictResolution() {
    if (!conflictData) return;
    try {
      await api.resolveConflict(repo, conflictData.path, resolvedText, true);
      onToast(`Resolved & staged ${conflictData.path}`, 'ok');
      selected = null;
      conflictData = null;
      onRepoMutated();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }
</script>

<div class="flex h-full overflow-hidden">
  <!-- Left Resizable Sidebar: File Lists & Commit Box -->
  <div style="width: {sidebarWidth}px;" class="shrink-0 bg-surface-1 flex flex-col overflow-hidden">
    <div class="flex items-center justify-between px-3.5 py-2.5 border-b border-border-subtle">
      <span class="text-xs font-semibold text-text-1">Working Tree</span>
      <div class="flex items-center gap-1">
        <button
          onclick={() => doStage([])}
          title="Stage all changes"
          class="px-2 py-1 rounded-lg bg-emerald-500/15 text-emerald-700 dark:text-emerald-400 hover:bg-emerald-500/25 text-[11px] font-medium flex items-center gap-1"
        >
          <Plus class="w-3 h-3" /> All
        </button>
        <button
          onclick={doStash}
          title="Stash working tree"
          class="p-1.5 rounded-lg bg-surface-2 text-text-2 hover:text-text-1"
        >
          <Archive class="w-3.5 h-3.5" />
        </button>
        <button
          onclick={onRepoMutated}
          title="Refresh status"
          class="p-1.5 rounded-lg bg-surface-2 text-text-2 hover:text-text-1"
        >
          <RefreshCw class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <div class="flex-1 overflow-y-auto divide-y divide-border-subtle">
      {#if status?.conflicted.length}
        <div class="p-2">
          <div class="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-red-600 dark:text-red-400 flex items-center gap-1">
            <AlertTriangle class="w-3 h-3" /> Conflicts ({status.conflicted.length})
          </div>
          {#each status.conflicted as item}
            <button
              onclick={() => selectItem(item, 'conflicted')}
              class="w-full text-left px-2.5 py-1.5 rounded-lg text-xs font-mono flex items-center justify-between gap-2 {selected?.entry.path === item.path && selected.group === 'conflicted'
                ? 'bg-red-500/20 text-red-700 dark:text-red-300'
                : 'text-red-600 dark:text-red-300/80 hover:bg-surface-2'}"
            >
              <span class="truncate">{item.path}</span>
              <span class="text-[10px] font-bold">U</span>
            </button>
          {/each}
        </div>
      {/if}

      <div class="p-2">
        <div class="flex items-center justify-between px-2 py-1">
          <span class="text-[10px] font-bold uppercase tracking-wider text-emerald-700 dark:text-emerald-400">
            Staged ({status?.staged.length ?? 0})
          </span>
          {#if status?.staged.length}
            <button onclick={() => doUnstage([])} class="text-[10px] text-text-3 hover:text-text-1">Unstage all</button>
          {/if}
        </div>
        {#each status?.staged ?? [] as item}
          <div
            class="group flex items-center gap-1 rounded-lg px-2 py-1 {selected?.entry.path === item.path && selected.group === 'staged'
              ? 'bg-accent/15 text-accent'
              : 'hover:bg-surface-2 text-text-2'}"
          >
            <button onclick={() => selectItem(item, 'staged')} class="flex-1 text-left truncate font-mono text-[11px]" title={item.path}>
              {item.path}
            </button>
            <button
              onclick={() => doUnstage([item.path])}
              title="Unstage"
              class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-text-2 hover:text-text-1"
            >
              <Minus class="w-3 h-3" />
            </button>
          </div>
        {/each}
      </div>

      <div class="p-2">
        <div class="flex items-center justify-between px-2 py-1">
          <span class="text-[10px] font-bold uppercase tracking-wider text-amber-700 dark:text-amber-400">
            Modified ({status?.unstaged.length ?? 0})
          </span>
        </div>
        {#each status?.unstaged ?? [] as item}
          <div
            class="group flex items-center gap-1 rounded-lg px-2 py-1 {selected?.entry.path === item.path && selected.group === 'unstaged'
              ? 'bg-accent/15 text-accent'
              : 'hover:bg-surface-2 text-text-2'}"
          >
            <button onclick={() => selectItem(item, 'unstaged')} class="flex-1 text-left truncate font-mono text-[11px]" title={item.path}>
              {item.path}
            </button>
            <button
              onclick={() => doStage([item.path])}
              title="Stage"
              class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-emerald-600 dark:text-emerald-400"
            >
              <Plus class="w-3 h-3" />
            </button>
            <button
              onclick={() => doDiscard(item.path)}
              title="Discard changes"
              class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-red-600 dark:text-red-400"
            >
              <Undo2 class="w-3 h-3" />
            </button>
          </div>
        {/each}
      </div>

      <div class="p-2">
        <div class="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-text-3">
          Untracked ({status?.untracked.length ?? 0})
        </div>
        {#each status?.untracked ?? [] as item}
          <div
            class="group flex items-center gap-1 rounded-lg px-2 py-1 {selected?.entry.path === item.path && selected.group === 'untracked'
              ? 'bg-accent/15 text-accent'
              : 'hover:bg-surface-2 text-text-2'}"
          >
            <button onclick={() => selectItem(item, 'untracked')} class="flex-1 text-left truncate font-mono text-[11px]" title={item.path}>
              {item.path}
            </button>
            <button
              onclick={() => doStage([item.path])}
              title="Stage file"
              class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-emerald-600 dark:text-emerald-400"
            >
              <Plus class="w-3 h-3" />
            </button>
            <button
              onclick={() => doDiscard(item.path)}
              title="Delete untracked file"
              class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-surface-3 text-red-600 dark:text-red-400"
            >
              <Undo2 class="w-3 h-3" />
            </button>
          </div>
        {/each}
      </div>
    </div>

    <!-- Commit Composer -->
    <div class="p-3 border-t border-border-subtle bg-surface-2/50 space-y-2.5">
      <div class="flex items-center justify-between gap-1.5">
        <div class="flex flex-wrap gap-1">
          {#each ['feat: ', 'fix: ', 'refactor: ', 'docs: '] as prefix}
            <button
              type="button"
              onclick={() => (commitMessage = prefix + commitMessage.replace(/^(feat|fix|refactor|docs|chore):\s*/, ''))}
              class="px-1.5 py-0.5 rounded-md bg-surface-1 border border-border-subtle text-[10px] font-mono text-text-2 hover:text-accent hover:border-accent/40"
            >
              {prefix.trim()}
            </button>
          {/each}
        </div>
        <div class="flex items-center gap-1 shrink-0">
          <select
            aria-label="Commit message draft engine"
            bind:value={draftEngine}
            class="px-1.5 py-0.5 rounded-md bg-surface-1 border border-border-subtle text-[10px] text-text-2"
          >
            <option value="smart_local">Smart</option>
            <option value="ollama">Ollama</option>
            <option value="open_ai_compatible">OpenAI</option>
            <option value="gemini">Gemini</option>
            <option value="anthropic">Claude</option>
          </select>
          <button
            type="button"
            onclick={draftCommitMsg}
            disabled={drafting || (status?.staged.length ?? 0) === 0}
            title="Generate Conventional Commit message from staged diff"
            class="px-2 py-0.5 rounded-md bg-accent-2/15 text-accent-2 hover:bg-accent-2/25 disabled:opacity-40 text-[10px] font-semibold flex items-center gap-1 transition-colors"
          >
            {#if drafting}<Loader2 class="w-3 h-3 animate-spin" />{:else}<Sparkles class="w-3 h-3" />{/if}
            Draft
          </button>
        </div>
      </div>
      <textarea
        bind:value={commitMessage}
        rows="3"
        placeholder="Commit message (Ctrl+Enter to commit)"
        onkeydown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') doCommit();
        }}
        class="w-full px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs text-text-1 placeholder:text-text-3 focus:outline-none focus:border-accent resize-none"
      ></textarea>
      <div class="flex items-center justify-between text-[11px] text-text-2">
        <label class="inline-flex items-center gap-1.5 cursor-pointer">
          <input type="checkbox" bind:checked={amend} class="accent-accent" /> Amend
        </label>
        <label class="inline-flex items-center gap-1.5 cursor-pointer">
          <input type="checkbox" bind:checked={sign} class="accent-accent" />
          <ShieldCheck class="w-3 h-3" /> Sign
        </label>
      </div>
      <button
        onclick={doCommit}
        disabled={committing || (!amend && (status?.staged.length ?? 0) === 0)}
        class="w-full py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs hover:brightness-110 disabled:opacity-40 transition-all flex items-center justify-center gap-1.5 shadow-sm shadow-accent/20"
      >
        {#if committing}
          <Loader2 class="w-3.5 h-3.5 animate-spin" /> Committing...
        {:else}
          <Check class="w-3.5 h-3.5" /> {amend ? 'Amend Commit' : `Commit (${status?.staged.length ?? 0} staged)`}
        {/if}
      </button>
    </div>
  </div>

  <!-- Draggable Split Divider Bar -->
  <SplitHandle
    size={sidebarWidth}
    min={230}
    max={580}
    defaultSize={320}
    onResize={setSidebarWidth}
    label="Resize working tree sidebar and diff pane"
  />

  <!-- Right Main Area: Diff / Comparator / 3-Way Conflict Resolver -->
  <div class="flex-1 min-w-0 overflow-hidden bg-surface-0">
    {#if selected?.group === 'conflicted' && conflictData}
      <div class="flex flex-col h-full">
        <div class="flex items-center justify-between px-4 py-2.5 border-b border-border-subtle bg-red-500/10">
          <div class="flex items-center gap-2 text-xs text-red-700 dark:text-red-300 font-semibold">
            <AlertTriangle class="w-4 h-4" />
            <span>3-Way Merge Conflict: {conflictData.path}</span>
          </div>
          <div class="flex items-center gap-2">
            <button
              onclick={() => (resolvedText = conflictData!.ours)}
              class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-accent font-medium"
            >
              Accept Ours
            </button>
            <button
              onclick={() => (resolvedText = conflictData!.theirs)}
              class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-accent-2 font-medium"
            >
              Accept Theirs
            </button>
            <button
              onclick={() => (resolvedText = conflictData!.ours + '\n' + conflictData!.theirs)}
              class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-1 font-medium"
            >
              Accept Both
            </button>
            <button
              onclick={saveConflictResolution}
              class="px-3 py-1 rounded-lg bg-emerald-500 text-slate-950 text-xs font-semibold hover:brightness-110"
            >
              Save & Mark Resolved
            </button>
          </div>
        </div>

        <div class="grid grid-cols-3 gap-2 p-3 h-[42%] border-b border-border-subtle overflow-hidden">
          <div class="flex flex-col rounded-xl border border-border-subtle bg-surface-1 overflow-hidden">
            <div class="px-3 py-1.5 text-[11px] font-semibold text-accent bg-surface-2">Ours (HEAD)</div>
            <pre class="flex-1 p-2.5 text-[11px] font-mono overflow-auto m-0">{conflictData.ours}</pre>
          </div>
          <div class="flex flex-col rounded-xl border border-border-subtle bg-surface-1 overflow-hidden">
            <div class="px-3 py-1.5 text-[11px] font-semibold text-text-2 bg-surface-2">Base (Common Ancestor)</div>
            <pre class="flex-1 p-2.5 text-[11px] font-mono overflow-auto m-0">{conflictData.base}</pre>
          </div>
          <div class="flex flex-col rounded-xl border border-border-subtle bg-surface-1 overflow-hidden">
            <div class="px-3 py-1.5 text-[11px] font-semibold text-accent-2 bg-surface-2">Theirs (Incoming)</div>
            <pre class="flex-1 p-2.5 text-[11px] font-mono overflow-auto m-0">{conflictData.theirs}</pre>
          </div>
        </div>

        <div class="flex-1 flex flex-col p-3 overflow-hidden">
          <div class="text-[11px] font-semibold text-text-2 mb-1.5">Final Resolved Output (Editable)</div>
          <textarea
            bind:value={resolvedText}
            class="flex-1 w-full p-3 rounded-xl bg-surface-1 border border-border-strong font-mono text-xs text-text-1 focus:outline-none focus:border-accent resize-none"
          ></textarea>
        </div>
      </div>
    {:else if selected}
      <ComparatorHost
        {repo}
        path={selected.entry.path}
        oldPath={selected.entry.old_path}
        oldRef={selected.group === 'staged' ? 'HEAD' : selected.group === 'untracked' ? 'EMPTY' : 'INDEX'}
        newRef={selected.group === 'staged' ? 'INDEX' : 'WORKTREE'}
        stagingMode={selected.group === 'unstaged' ? 'unstaged' : selected.group === 'staged' ? 'staged' : null}
        onStagingChanged={onRepoMutated}
        {onOpenFileHistory}
      />
    {:else}
      <div class="flex flex-col items-center justify-center h-full text-text-3 text-xs gap-2">
        <FileEdit class="w-8 h-8 opacity-35" />
        <p>Working tree is clean — no uncommitted changes.</p>
      </div>
    {/if}
  </div>
</div>

<InputActionModal
  open={stashModalOpen}
  title="Stash Working Tree Changes"
  label="Stash Description"
  placeholder="WIP: refactor parser"
  confirmLabel="Stash Changes"
  onClose={() => (stashModalOpen = false)}
  onConfirm={confirmStash}
/>
