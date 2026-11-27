<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { X, ArrowUp, ArrowDown, Layers, Play } from 'lucide-svelte';
  import { api } from '../api';
  import type { CommitNode } from '../types';

  interface Props {
    open: boolean;
    repo: string;
    ontoSha: string;
    initialCommits: CommitNode[];
    onClose: () => void;
    onDone: () => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { open, repo, ontoSha, initialCommits, onClose, onDone, onToast }: Props = $props();

  let items = $state<Array<{ action: string; sha: string; subject: string }>>([]);
  let running = $state(false);

  $effect(() => {
    if (open) {
      // Git interactive rebase expects oldest-first order
      items = [...initialCommits].reverse().map((c) => ({
        action: 'pick',
        sha: c.short_sha,
        subject: c.subject,
      }));
    }
  });

  function move(idx: number, dir: -1 | 1) {
    const target = idx + dir;
    if (target < 0 || target >= items.length) return;
    const copy = [...items];
    const [el] = copy.splice(idx, 1);
    copy.splice(target, 0, el);
    items = copy;
  }

  async function execute() {
    running = true;
    try {
      await api.interactiveRebase(repo, ontoSha, items);
      onToast('Interactive rebase completed!', 'ok');
      onDone();
      onClose();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      running = false;
    }
  }
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label="Visual Interactive Rebase"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 wit-glass p-4"
    transition:fade={{ duration: 150 }}
  >
    <button type="button" aria-label="Close rebase dialog" onclick={onClose} class="fixed inset-0 cursor-default"></button>
    <div
      class="relative z-10 w-full max-w-2xl rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden"
      transition:scale={{ duration: 180, start: 0.96 }}
    >
      <div class="flex items-center justify-between px-5 py-3.5 border-b border-border-subtle bg-surface-2/60">
        <div class="flex items-center gap-2 text-sm font-semibold text-text-1">
          <Layers class="w-4 h-4 text-accent" />
          <span>Visual Interactive Rebase</span>
          <span class="font-mono text-xs text-text-3">onto {ontoSha.slice(0, 7)}</span>
        </div>
        <button onclick={onClose} class="p-1 rounded-lg hover:bg-surface-3 text-text-2"><X class="w-4 h-4" /></button>
      </div>

      <div class="p-4 max-h-[60vh] overflow-y-auto space-y-2">
        {#each items as item, idx}
          <div class="flex items-center gap-2 px-3 py-2 rounded-xl bg-surface-0 border border-border-subtle">
            <select
              bind:value={item.action}
              class="px-2 py-1 rounded-lg bg-surface-2 border border-border-strong text-xs font-mono font-semibold text-accent"
            >
              <option value="pick">pick</option>
              <option value="squash">squash</option>
              <option value="fixup">fixup</option>
              <option value="drop">drop</option>
            </select>
            <span class="font-mono text-xs text-text-3">{item.sha}</span>
            <span class="flex-1 text-xs text-text-1 truncate {item.action === 'drop' ? 'line-through opacity-50' : ''}">
              {item.subject}
            </span>
            <button onclick={() => move(idx, -1)} disabled={idx === 0} class="p-1 rounded hover:bg-surface-2 disabled:opacity-30">
              <ArrowUp class="w-3.5 h-3.5" />
            </button>
            <button onclick={() => move(idx, 1)} disabled={idx === items.length - 1} class="p-1 rounded hover:bg-surface-2 disabled:opacity-30">
              <ArrowDown class="w-3.5 h-3.5" />
            </button>
          </div>
        {/each}
      </div>

      <div class="flex items-center justify-end gap-2 px-5 py-3 border-t border-border-subtle bg-surface-2/40">
        <button onclick={onClose} class="px-4 py-1.5 rounded-xl text-xs text-text-2 hover:bg-surface-3">Cancel</button>
        <button
          onclick={execute}
          disabled={running}
          class="px-4 py-1.5 rounded-xl bg-accent text-slate-950 font-semibold text-xs flex items-center gap-1.5"
        >
          <Play class="w-3.5 h-3.5" /> {running ? 'Rebasing...' : 'Execute Rebase'}
        </button>
      </div>
    </div>
  </div>
{/if}
