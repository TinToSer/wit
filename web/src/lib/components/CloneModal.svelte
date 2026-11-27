<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import {
    X,
    GitFork,
    FolderTree,
    HardDriveDownload,
    Sparkles,
    ChevronDown,
    ChevronUp,
    CheckCircle2,
    AlertCircle,
    Loader2,
    FolderSearch,
  } from 'lucide-svelte';
  import { api } from '../api';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import type { CloneMode, CloneProgress } from '../types';

  interface Props {
    open: boolean;
    activeProgress: CloneProgress | null;
    onClose: () => void;
    onCloned: (repoPath: string) => void;
    onJobStarted: (jobId: string) => void;
  }

  let { open, activeProgress, onClose, onCloned, onJobStarted }: Props = $props();

  let url = $state('');
  let destination = $state('');
  // Toggle switch state: false = Tree Info Only (fast partial clone), true = Full Data
  let isFullData = $state(false);
  let treeless = $state(false);
  let showAdvanced = $state(false);
  let branch = $state('');
  let depth = $state('');
  let recurseSubmodules = $state(false);
  let submitting = $state(false);
  let localError = $state('');
  let browserOpen = $state(false);

  let cloneMode: CloneMode = $derived(isFullData ? 'full_data' : 'tree_only');

  function repoNameFromUrl(rawUrl: string): string {
    const clean = rawUrl.trim().replace(/\.git$/, '').replace(/\/$/, '');
    return clean.split(/[/:]/).pop() || '';
  }

  function onPickedDestination(folder: string) {
    const name = repoNameFromUrl(url);
    const trimmed = folder.replace(/[\\/]+$/, '');
    if (name && !trimmed.toLowerCase().endsWith(name.toLowerCase())) {
      const sep = trimmed.includes('\\') ? '\\' : '/';
      destination = `${trimmed}${sep}${name}`;
    } else {
      destination = folder;
    }
  }

  function autoSuggestDest() {
    if (!url.trim() || destination.trim()) return;
    const clean = url.trim().replace(/\.git$/, '').replace(/\/$/, '');
    const name = clean.split(/[/:]/).pop();
    if (name) {
      destination = `C:\\Users\\DYDX\\${name}`;
    }
  }

  async function submitClone() {
    localError = '';
    if (!url.trim() || !destination.trim()) {
      localError = 'Please enter both a repository URL and destination folder.';
      return;
    }
    submitting = true;
    try {
      const res = await api.cloneRepo({
        url: url.trim(),
        destination: destination.trim(),
        mode: cloneMode,
        treeless: !isFullData && treeless,
        depth: depth.trim() ? Number(depth) : null,
        branch: branch.trim() || null,
        recurse_submodules: recurseSubmodules,
      });
      onJobStarted(res.job_id);
    } catch (e: unknown) {
      localError = e instanceof Error ? e.message : String(e);
      submitting = false;
    }
  }

  $effect(() => {
    if (activeProgress?.done) {
      submitting = false;
      if (activeProgress.success && activeProgress.repo_path) {
        const clonedPath = activeProgress.repo_path;
        setTimeout(() => {
          onCloned(clonedPath);
          onClose();
        }, 600);
      }
    }
  });
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label="Clone Repository"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 wit-glass p-4"
    transition:fade={{ duration: 160 }}
  >
    <button
      type="button"
      aria-label="Close clone dialog"
      onclick={() => !submitting && onClose()}
      class="fixed inset-0 cursor-default"
    ></button>
    <div
      class="relative z-10 w-full max-w-xl rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden"
      transition:scale={{ duration: 200, start: 0.95, easing: cubicOut }}
    >
      <!-- Header -->
      <div class="flex items-center justify-between px-6 py-4 border-b border-border-subtle bg-surface-2/60">
        <div class="flex items-center gap-2.5">
          <div class="w-8 h-8 rounded-xl bg-accent/15 text-accent flex items-center justify-center">
            <GitFork class="w-4 h-4" />
          </div>
          <div>
            <h2 class="text-sm font-semibold text-text-1">Clone Repository</h2>
            <p class="text-[11px] text-text-2">Choose instant metadata-only clone or full offline payload</p>
          </div>
        </div>
        <button
          onclick={onClose}
          disabled={submitting}
          class="p-1.5 rounded-lg text-text-2 hover:text-text-1 hover:bg-surface-3 transition-colors"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Body -->
      <div class="p-6 space-y-5">
        <!-- URL & Destination -->
        <div class="space-y-3">
          <div>
            <label class="block text-xs font-medium text-text-2 mb-1.5" for="clone-url">Repository URL</label>
            <input
              id="clone-url"
              type="text"
              bind:value={url}
              onblur={autoSuggestDest}
              placeholder="https://github.com/org/repo.git or git@github.com:org/repo.git"
              class="w-full px-3.5 py-2.5 rounded-xl bg-surface-0 border border-border-strong text-text-1 placeholder:text-text-3 focus:outline-none focus:border-accent font-mono text-xs transition-colors"
            />
          </div>
          <div>
            <label class="block text-xs font-medium text-text-2 mb-1.5" for="clone-dest">Destination Directory</label>
            <div class="flex items-center gap-2">
              <input
                id="clone-dest"
                type="text"
                bind:value={destination}
                placeholder="C:\Users\DYDX\projects\repo"
                class="flex-1 px-3.5 py-2.5 rounded-xl bg-surface-0 border border-border-strong text-text-1 placeholder:text-text-3 focus:outline-none focus:border-accent font-mono text-xs transition-colors"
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
        </div>

        <!-- Clone Mode Toggle Switch Card -->
        <div class="rounded-xl border border-border-strong bg-surface-0/70 p-4 space-y-3.5">
          <div class="flex items-center justify-between gap-4">
            <span class="text-xs font-semibold uppercase tracking-wider text-text-2">Clone Data Mode</span>
            <span
              class="text-[11px] px-2 py-0.5 rounded-full font-medium {isFullData
                ? 'bg-accent-2/15 text-accent-2'
                : 'bg-emerald-500/15 text-ok'}"
            >
              {isFullData ? 'Full Offline Copy' : 'Ultra-Fast · Minimal Disk/RAM'}
            </span>
          </div>

          <!-- Animated Pill Toggle Switch -->
          <div class="relative grid grid-cols-2 p-1 rounded-xl bg-surface-2 border border-border-subtle">
            <div
              class="absolute top-1 bottom-1 w-[calc(50%-4px)] rounded-lg shadow-sm transition-transform duration-300 ease-out {isFullData
                ? 'translate-x-[calc(100%+4px)] bg-accent-2/20 border border-accent-2/40'
                : 'translate-x-0 bg-accent/20 border border-accent/40'}"
            ></div>

            <button
              type="button"
              onclick={() => (isFullData = false)}
              class="relative z-10 flex items-center justify-center gap-2 py-2.5 px-3 rounded-lg text-xs font-semibold transition-colors {!isFullData
                ? 'text-accent'
                : 'text-text-2 hover:text-text-1'}"
            >
              <FolderTree class="w-4 h-4" />
              <span>Only Tree Info</span>
            </button>

            <button
              type="button"
              onclick={() => (isFullData = true)}
              class="relative z-10 flex items-center justify-center gap-2 py-2.5 px-3 rounded-lg text-xs font-semibold transition-colors {isFullData
                ? 'text-accent-2'
                : 'text-text-2 hover:text-text-1'}"
            >
              <HardDriveDownload class="w-4 h-4" />
              <span>Full Data</span>
            </button>
          </div>

          <!-- Mode Explanation -->
          {#if !isFullData}
            <div class="flex items-start gap-2.5 text-xs text-text-2 bg-accent/5 border border-accent/20 rounded-lg p-3">
              <Sparkles class="w-4 h-4 text-accent shrink-0 mt-0.5" />
              <div class="space-y-1.5">
                <p class="text-text-1 font-medium">
                  Partial Clone (<code class="font-mono text-[11px] text-accent">{treeless ? '--filter=tree:0' : '--filter=blob:none'}</code>)
                </p>
                <p class="leading-relaxed">
                  Instantly fetches the full commit graph & directory tree structure with zero historical file blobs. Files are downloaded transparently on-demand when opened or diffed.
                </p>
                <label class="inline-flex items-center gap-2 pt-1 cursor-pointer select-none">
                  <input type="checkbox" bind:checked={treeless} class="accent-accent rounded" />
                  <span class="text-[11px] text-text-2">Ultra-light treeless mode (<code class="font-mono">--filter=tree:0</code>) for monorepos</span>
                </label>
              </div>
            </div>
          {:else}
            <div class="flex items-start gap-2.5 text-xs text-text-2 bg-accent-2/5 border border-accent-2/20 rounded-lg p-3">
              <HardDriveDownload class="w-4 h-4 text-accent-2 shrink-0 mt-0.5" />
              <div>
                <p class="text-text-1 font-medium">Complete Local Repository</p>
                <p class="leading-relaxed mt-0.5">
                  Downloads all commits, directory trees, and every historical file blob locally. Best for 100% offline history inspection, blame, and deep diff searches.
                </p>
              </div>
            </div>
          {/if}
        </div>

        <!-- Advanced Options -->
        <div>
          <button
            type="button"
            onclick={() => (showAdvanced = !showAdvanced)}
            class="flex items-center gap-1.5 text-xs text-text-2 hover:text-text-1 transition-colors"
          >
            {#if showAdvanced}
              <ChevronUp class="w-3.5 h-3.5" />
            {:else}
              <ChevronDown class="w-3.5 h-3.5" />
            {/if}
            <span>Advanced clone options</span>
          </button>

          {#if showAdvanced}
            <div class="mt-3 grid grid-cols-2 gap-3 p-3.5 rounded-xl bg-surface-0 border border-border-subtle">
              <div>
                <label class="block text-[11px] text-text-2 mb-1" for="clone-branch">Specific Branch (optional)</label>
                <input
                  id="clone-branch"
                  type="text"
                  bind:value={branch}
                  placeholder="main"
                  class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono text-text-1"
                />
              </div>
              <div>
                <label class="block text-[11px] text-text-2 mb-1" for="clone-depth">Shallow Depth (optional)</label>
                <input
                  id="clone-depth"
                  type="number"
                  min="1"
                  bind:value={depth}
                  placeholder="Full history"
                  class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono text-text-1"
                />
              </div>
              <label class="col-span-2 inline-flex items-center gap-2 text-xs text-text-2 cursor-pointer">
                <input type="checkbox" bind:checked={recurseSubmodules} class="accent-accent" />
                <span>Initialize and clone submodules recursively</span>
              </label>
            </div>
          {/if}
        </div>

        <!-- Live Streaming Progress -->
        {#if activeProgress}
          <div class="rounded-xl bg-surface-0 border border-border-strong p-3.5 space-y-2">
            <div class="flex items-center justify-between text-xs">
              <div class="flex items-center gap-2">
                {#if activeProgress.done && activeProgress.success}
                  <CheckCircle2 class="w-4 h-4 text-emerald-400" />
                {:else if activeProgress.done && !activeProgress.success}
                  <AlertCircle class="w-4 h-4 text-red-400" />
                {:else}
                  <Loader2 class="w-4 h-4 text-accent animate-spin" />
                {/if}
                <span class="font-medium capitalize text-text-1">{activeProgress.stage}</span>
              </div>
              {#if activeProgress.percent !== null}
                <span class="font-mono text-accent">{activeProgress.percent}%</span>
              {/if}
            </div>
            <div class="h-1.5 rounded-full bg-surface-2 overflow-hidden">
              <div
                class="h-full rounded-full transition-all duration-200 {activeProgress.done && !activeProgress.success
                  ? 'bg-red-500'
                  : 'bg-gradient-to-r from-accent to-accent-2'}"
                style="width: {activeProgress.percent ?? (activeProgress.done ? 100 : 35)}%"
              ></div>
            </div>
            <p class="text-[11px] font-mono text-text-2 truncate">{activeProgress.error || activeProgress.message}</p>
          </div>
        {/if}

        {#if localError}
          <div class="text-xs text-red-400 bg-red-500/10 border border-red-500/25 rounded-lg px-3 py-2">
            {localError}
          </div>
        {/if}
      </div>

      <!-- Footer -->
      <div class="flex items-center justify-end gap-2.5 px-6 py-3.5 border-t border-border-subtle bg-surface-2/40">
        <button
          type="button"
          onclick={onClose}
          disabled={submitting}
          class="px-4 py-2 rounded-xl text-xs font-medium text-text-2 hover:text-text-1 hover:bg-surface-3 transition-colors"
        >
          Cancel
        </button>
        <button
          type="button"
          onclick={submitClone}
          disabled={submitting}
          class="px-5 py-2 rounded-xl text-xs font-semibold bg-accent text-on-accent hover:brightness-110 active:scale-[0.98] disabled:opacity-50 transition-all flex items-center gap-2 shadow-lg shadow-accent/20"
        >
          {#if submitting}
            <Loader2 class="w-3.5 h-3.5 animate-spin" />
            <span>Cloning...</span>
          {:else}
            <GitFork class="w-3.5 h-3.5" />
            <span>Clone ({isFullData ? 'Full Data' : 'Tree Info Only'})</span>
          {/if}
        </button>
      </div>
    </div>
  </div>
{/if}

<FileBrowserModal
  open={browserOpen}
  mode="dir"
  title="Choose Clone Destination Folder"
  initialPath={destination}
  onClose={() => (browserOpen = false)}
  onSelect={onPickedDestination}
/>
