<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { X, History, Loader2 } from 'lucide-svelte';
  import { api } from '../api';
  import ComparatorHost from './ComparatorHost.svelte';
  import SplitHandle from './SplitHandle.svelte';
  import type { CommitNode } from '../types';

  interface Props {
    open: boolean;
    repo: string;
    path: string;
    onClose: () => void;
  }

  let { open, repo, path, onClose }: Props = $props();

  let commits = $state<CommitNode[]>([]);
  let loading = $state(false);
  let selectedIdx = $state(0);
  let diffMode = $state<'parent' | 'head'>('parent');
  let listWidth = $state(320);

  let activeCommit = $derived(commits[selectedIdx] ?? null);
  let oldRef = $derived(
    diffMode === 'head'
      ? activeCommit?.sha ?? 'HEAD'
      : activeCommit?.parents[0] ?? 'EMPTY'
  );
  let newRef = $derived(diffMode === 'head' ? 'HEAD' : activeCommit?.sha ?? 'HEAD');

  $effect(() => {
    if (!open || !repo || !path) return;
    loading = true;
    selectedIdx = 0;
    api
      .fileHistory(repo, path, 120)
      .then((list) => {
        commits = list;
      })
      .finally(() => {
        loading = false;
      });
  });
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label="File history time travel"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 wit-glass p-4"
    transition:fade={{ duration: 140 }}
  >
    <button type="button" aria-label="Close file history" onclick={onClose} class="fixed inset-0 cursor-default"></button>

    <div
      class="relative z-10 w-full max-w-6xl h-[82vh] rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden flex flex-col wit-card"
      transition:scale={{ duration: 170, start: 0.96, easing: cubicOut }}
    >
      <div class="flex items-center justify-between gap-3 px-5 py-3 border-b border-border-subtle bg-surface-2/60 shrink-0">
        <div class="flex items-center gap-2 min-w-0">
          <History class="w-4 h-4 text-accent shrink-0" />
          <span class="text-sm font-semibold text-text-1 shrink-0">File History</span>
          <span class="font-mono text-xs text-accent truncate">{path}</span>
          <span class="text-[11px] text-text-3 font-mono shrink-0">({commits.length} revisions)</span>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          <div class="flex rounded-lg bg-surface-1 border border-border-subtle p-0.5 text-[11px]">
            <button
              type="button"
              onclick={() => (diffMode = 'parent')}
              class="px-2.5 py-1 rounded-md font-medium transition-colors {diffMode === 'parent'
                ? 'bg-accent text-on-accent'
                : 'text-text-2 hover:text-text-1'}"
            >
              vs Previous
            </button>
            <button
              type="button"
              onclick={() => (diffMode = 'head')}
              class="px-2.5 py-1 rounded-md font-medium transition-colors {diffMode === 'head'
                ? 'bg-accent text-on-accent'
                : 'text-text-2 hover:text-text-1'}"
            >
              vs HEAD
            </button>
          </div>
          <button type="button" onclick={onClose} class="p-1.5 rounded-lg hover:bg-surface-3 text-text-2 hover:text-text-1">
            <X class="w-4 h-4" />
          </button>
        </div>
      </div>

      <div class="flex-1 flex overflow-hidden">
        <!-- Commit timeline -->
        <div style="width: {listWidth}px;" class="shrink-0 bg-surface-0/70 overflow-y-auto divide-y divide-border-subtle/50">
          {#if loading}
            <div class="flex items-center justify-center h-40 gap-2 text-xs text-text-2">
              <Loader2 class="w-4 h-4 animate-spin text-accent" /> Loading history...
            </div>
          {:else}
            {#each commits as c, idx (c.sha)}
              <button
                type="button"
                onclick={() => (selectedIdx = idx)}
                class="w-full text-left px-3.5 py-2.5 transition-colors space-y-1 {selectedIdx === idx
                  ? 'bg-accent/14 border-l-2 border-accent'
                  : 'hover:bg-surface-2/70'}"
              >
                <div class="flex items-center justify-between gap-2 text-[11px]">
                  <span class="font-mono text-accent font-semibold">{c.short_sha}</span>
                  <span class="text-text-3 tabular-nums">{new Date(c.author_time * 1000).toLocaleDateString()}</span>
                </div>
                <div class="text-xs font-medium text-text-1 line-clamp-2">{c.subject}</div>
                <div class="text-[10px] text-text-3">{c.author_name}</div>
              </button>
            {:else}
              <div class="p-8 text-center text-xs text-text-3">No history found for this file.</div>
            {/each}
          {/if}
        </div>

        <SplitHandle
          size={listWidth}
          min={220}
          max={520}
          defaultSize={320}
          onResize={(w) => (listWidth = w)}
          label="Resize file history list and diff pane"
        />

        <div class="flex-1 min-w-0 overflow-hidden">
          {#if activeCommit}
            <ComparatorHost {repo} {path} {oldRef} {newRef} />
          {:else}
            <div class="flex items-center justify-center h-full text-xs text-text-3">Select a revision to inspect</div>
          {/if}
        </div>
      </div>
    </div>
  </div>
{/if}
