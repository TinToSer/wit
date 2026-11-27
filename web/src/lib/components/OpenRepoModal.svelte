<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { X, FolderOpen, FolderPlus, Clock, FolderSearch } from 'lucide-svelte';
  import { api } from '../api';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import type { RecentRepo } from '../types';

  interface Props {
    open: boolean;
    currentRepo: string;
    recentRepos: RecentRepo[];
    onClose: () => void;
    onOpened: (repoPath: string) => void;
  }

  let { open, currentRepo, recentRepos, onClose, onOpened }: Props = $props();

  let mode = $state<'open' | 'init'>('open');
  let pathInput = $state('');
  let defaultBranch = $state('main');
  let busy = $state(false);
  let error = $state('');
  let browserOpen = $state(false);

  $effect(() => {
    if (open) {
      pathInput = currentRepo || '';
      error = '';
    }
  });

  async function submit() {
    error = '';
    if (!pathInput.trim()) {
      error = 'Please enter a repository path.';
      return;
    }
    busy = true;
    try {
      const info =
        mode === 'open'
          ? await api.openRepo(pathInput.trim())
          : await api.initRepo(pathInput.trim(), defaultBranch.trim() || 'main');
      onOpened(info.path);
      onClose();
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label="Open or initialize repository"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 wit-glass p-4"
    transition:fade={{ duration: 140 }}
  >
    <button type="button" aria-label="Close modal" onclick={onClose} class="fixed inset-0 cursor-default"></button>
    <div
      class="relative z-10 w-full max-w-lg rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden"
      transition:scale={{ duration: 170, start: 0.96, easing: cubicOut }}
    >
      <div class="flex items-center justify-between px-5 py-3.5 border-b border-border-subtle bg-surface-2/60">
        <div class="flex items-center gap-2 text-sm font-semibold text-text-1">
          {#if mode === 'open'}
            <FolderOpen class="w-4 h-4 text-accent" />
            <span>Open Local Repository</span>
          {:else}
            <FolderPlus class="w-4 h-4 text-emerald-500" />
            <span>Initialize New Repository</span>
          {/if}
        </div>
        <button onclick={onClose} class="p-1 rounded-lg hover:bg-surface-3 text-text-2"><X class="w-4 h-4" /></button>
      </div>

      <div class="p-5 space-y-4">
        <div class="grid grid-cols-2 p-1 rounded-xl bg-surface-2 border border-border-subtle">
          <button
            type="button"
            onclick={() => (mode = 'open')}
            class="py-1.5 rounded-lg text-xs font-semibold transition-colors {mode === 'open'
              ? 'bg-surface-1 text-accent shadow-xs'
              : 'text-text-2 hover:text-text-1'}"
          >
            Open Existing
          </button>
          <button
            type="button"
            onclick={() => (mode = 'init')}
            class="py-1.5 rounded-lg text-xs font-semibold transition-colors {mode === 'init'
              ? 'bg-surface-1 text-emerald-600 dark:text-emerald-400 shadow-xs'
              : 'text-text-2 hover:text-text-1'}"
          >
            Initialize New (git init)
          </button>
        </div>

        <div class="space-y-3">
          <div>
            <label for="open-repo-path" class="block text-xs font-medium text-text-2 mb-1">Local Directory Path</label>
            <div class="flex items-center gap-2">
              <input
                id="open-repo-path"
                bind:value={pathInput}
                onkeydown={(e) => e.key === 'Enter' && submit()}
                placeholder="C:\Users\DYDX\my-project"
                class="flex-1 px-3.5 py-2.5 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono text-text-1 focus:outline-none focus:border-accent"
              />
              <button
                type="button"
                onclick={() => (browserOpen = true)}
                class="px-3.5 py-2.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs font-medium text-text-1 flex items-center gap-1.5 shrink-0 transition-colors"
              >
                <FolderSearch class="w-3.5 h-3.5 text-accent" /> Browse...
              </button>
            </div>
          </div>

          {#if mode === 'init'}
            <div>
              <label for="init-branch" class="block text-xs font-medium text-text-2 mb-1">Default Branch Name</label>
              <input
                id="init-branch"
                bind:value={defaultBranch}
                placeholder="main"
                class="w-full px-3.5 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono text-text-1 focus:outline-none focus:border-accent"
              />
            </div>
          {/if}
        </div>

        {#if error}
          <div class="text-xs text-red-600 dark:text-red-400 bg-red-500/10 border border-red-500/25 rounded-lg px-3 py-2">
            {error}
          </div>
        {/if}

        {#if mode === 'open' && recentRepos.length > 0}
          <div class="space-y-1.5">
            <div class="text-[11px] font-semibold uppercase tracking-wider text-text-3 flex items-center gap-1.5">
              <Clock class="w-3 h-3" /> Recent Repositories
            </div>
            <div class="max-h-44 overflow-y-auto rounded-xl border border-border-subtle divide-y divide-border-subtle bg-surface-0">
              {#each recentRepos as r}
                <button
                  type="button"
                  onclick={() => {
                    onOpened(r.path);
                    onClose();
                  }}
                  class="w-full text-left px-3 py-2 hover:bg-surface-2 transition-colors flex flex-col"
                >
                  <span class="text-xs font-semibold text-text-1">{r.name}</span>
                  <span class="text-[11px] font-mono text-text-3 truncate">{r.path}</span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </div>

      <div class="flex items-center justify-end gap-2 px-5 py-3 border-t border-border-subtle bg-surface-2/40">
        <button type="button" onclick={onClose} class="px-4 py-1.5 rounded-xl text-xs text-text-2 hover:bg-surface-3">Cancel</button>
        <button
          type="button"
          onclick={submit}
          disabled={busy}
          class="px-4 py-1.5 rounded-xl bg-accent text-on-accent font-semibold text-xs hover:brightness-110 disabled:opacity-50"
        >
          {busy ? 'Working...' : mode === 'open' ? 'Open Repository' : 'Initialize Repository'}
        </button>
      </div>
    </div>
  </div>
{/if}

<FileBrowserModal
  open={browserOpen}
  mode="dir"
  title={mode === 'open' ? 'Select Git Repository Folder' : 'Select Folder to Initialize Repository'}
  initialPath={pathInput || currentRepo}
  onClose={() => (browserOpen = false)}
  onSelect={(p) => (pathInput = p)}
/>
