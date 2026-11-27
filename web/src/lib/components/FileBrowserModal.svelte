<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import {
    X,
    Folder,
    FolderGit2,
    FileCode2,
    ArrowUp,
    HardDrive,
    Home,
    FolderPlus,
    ExternalLink,
    Search,
    Check,
    Loader2,
  } from 'lucide-svelte';
  import { api } from '../api';

  interface Props {
    open: boolean;
    mode?: 'dir' | 'file';
    title?: string;
    initialPath?: string;
    onClose: () => void;
    onSelect: (selectedPath: string) => void;
  }

  let {
    open,
    mode = 'dir',
    title = mode === 'file' ? 'Browse File' : 'Browse Folder',
    initialPath = '',
    onClose,
    onSelect,
  }: Props = $props();

  let currentPath = $state('');
  let parentPath = $state<string | null>(null);
  let drives = $state<string[]>([]);
  let shortcuts = $state<Array<{ name: string; path: string }>>([]);
  let entries = $state<
    Array<{ name: string; path: string; is_dir: boolean; is_git_repo: boolean; size: number | null }>
  >([]);
  let pathBar = $state('');
  let filter = $state('');
  let selectedEntry = $state<{ name: string; path: string; is_dir: boolean; is_git_repo: boolean } | null>(null);
  let loading = $state(false);
  let nativeBusy = $state(false);
  let error = $state('');
  let showNewFolder = $state(false);
  let newFolderName = $state('');

  let filteredEntries = $derived(
    filter.trim()
      ? entries.filter((e) => e.name.toLowerCase().includes(filter.trim().toLowerCase()))
      : entries
  );

  async function browse(targetPath: string) {
    loading = true;
    error = '';
    selectedEntry = null;
    try {
      const res = await api.fsList(targetPath, mode === 'file');
      currentPath = res.current_path;
      pathBar = res.current_path;
      parentPath = res.parent_path;
      drives = res.drives;
      shortcuts = res.shortcuts;
      entries = res.entries;
      filter = '';
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (open) {
      showNewFolder = false;
      newFolderName = '';
      browse(initialPath || '');
    }
  });

  async function createFolder() {
    if (!newFolderName.trim() || !currentPath) return;
    try {
      const res = await api.fsMkdir(currentPath, newFolderName.trim());
      newFolderName = '';
      showNewFolder = false;
      await browse(res.path);
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  async function openNativeDialog() {
    nativeBusy = true;
    error = '';
    try {
      const res = await api.fsPickNative(mode, currentPath, title);
      if (res.path) {
        onSelect(res.path);
        onClose();
      }
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      nativeBusy = false;
    }
  }

  function confirmSelection() {
    if (mode === 'file') {
      if (selectedEntry && !selectedEntry.is_dir) {
        onSelect(selectedEntry.path);
        onClose();
      }
    } else {
      const chosen = selectedEntry?.is_dir ? selectedEntry.path : currentPath;
      if (chosen) {
        onSelect(chosen);
        onClose();
      }
    }
  }
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label={title}
    class="fixed inset-0 z-[60] flex items-center justify-center bg-black/65 wit-glass p-4"
    transition:fade={{ duration: 130 }}
  >
    <button type="button" aria-label="Close file browser" onclick={onClose} class="fixed inset-0 cursor-default"></button>

    <div
      class="relative z-10 w-full max-w-3xl h-[540px] max-h-[86vh] rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden flex flex-col wit-card"
      transition:scale={{ duration: 160, start: 0.96, easing: cubicOut }}
    >
      <!-- Header -->
      <div class="flex items-center justify-between gap-2 px-5 py-3 border-b border-border-subtle bg-surface-2/60 shrink-0">
        <div class="flex items-center gap-2 text-sm font-semibold text-text-1">
          <Folder class="w-4 h-4 text-accent" />
          <span>{title}</span>
          <span class="text-[10px] font-mono uppercase px-1.5 py-0.5 rounded bg-surface-3 text-text-2">
            {mode === 'file' ? 'File Picker' : 'Folder Picker'}
          </span>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={openNativeDialog}
            disabled={nativeBusy}
            title="Open native OS Explorer / Finder dialog"
            class="px-2.5 py-1 rounded-lg bg-surface-1 border border-border-strong hover:bg-surface-3 text-[11px] font-medium text-text-1 flex items-center gap-1.5 transition-colors disabled:opacity-50"
          >
            {#if nativeBusy}
              <Loader2 class="w-3 h-3 animate-spin text-accent" />
            {:else}
              <ExternalLink class="w-3 h-3 text-accent" />
            {/if}
            <span>OS Dialog</span>
          </button>
          <button type="button" onclick={onClose} class="p-1.5 rounded-lg hover:bg-surface-3 text-text-2 hover:text-text-1">
            <X class="w-4 h-4" />
          </button>
        </div>
      </div>

      <!-- Path Bar + Up + New Folder + Filter -->
      <div class="flex items-center gap-2 px-4 py-2.5 border-b border-border-subtle bg-surface-0/70 shrink-0">
        <button
          type="button"
          onclick={() => parentPath && browse(parentPath)}
          disabled={!parentPath}
          title="Parent directory"
          class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-1 disabled:opacity-35 transition-colors"
        >
          <ArrowUp class="w-3.5 h-3.5" />
        </button>
        <input
          bind:value={pathBar}
          onkeydown={(e) => e.key === 'Enter' && browse(pathBar)}
          aria-label="Current directory path"
          class="flex-1 px-3 py-1.5 rounded-lg bg-surface-1 border border-border-strong font-mono text-xs text-text-1 focus:outline-none focus:border-accent"
        />
        <div class="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong w-40">
          <Search class="w-3 h-3 text-text-3 shrink-0" />
          <input
            bind:value={filter}
            placeholder="Filter..."
            class="w-full bg-transparent text-xs text-text-1 placeholder:text-text-3 focus:outline-none"
          />
        </div>
        {#if mode === 'dir'}
          <button
            type="button"
            onclick={() => (showNewFolder = !showNewFolder)}
            title="Create new folder"
            class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-text-1 transition-colors"
          >
            <FolderPlus class="w-3.5 h-3.5 text-accent" />
          </button>
        {/if}
      </div>

      {#if showNewFolder}
        <div class="flex items-center gap-2 px-4 py-2 bg-accent/8 border-b border-accent/25 shrink-0">
          <input
            bind:value={newFolderName}
            onkeydown={(e) => e.key === 'Enter' && createFolder()}
            placeholder="New folder name..."
            class="flex-1 px-2.5 py-1 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono text-text-1"
          />
          <button
            type="button"
            onclick={createFolder}
            class="px-3 py-1 rounded-lg bg-accent text-on-accent text-xs font-semibold"
          >
            Create
          </button>
        </div>
      {/if}

      <!-- Main Split: Places Rail + Directory Listing -->
      <div class="flex-1 flex overflow-hidden">
        <!-- Quick Shortcuts & Drives -->
        <aside class="w-40 shrink-0 border-r border-border-subtle bg-surface-0/50 p-2.5 overflow-y-auto space-y-4">
          <div class="space-y-0.5">
            <div class="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-text-3">Places</div>
            {#each shortcuts as s}
              <button
                type="button"
                onclick={() => browse(s.path)}
                class="w-full text-left px-2 py-1.5 rounded-lg text-xs flex items-center gap-2 transition-colors {currentPath.toLowerCase() === s.path.toLowerCase()
                  ? 'bg-accent/15 text-accent font-medium'
                  : 'text-text-2 hover:bg-surface-2 hover:text-text-1'}"
              >
                <Home class="w-3.5 h-3.5 shrink-0 opacity-75" />
                <span class="truncate">{s.name}</span>
              </button>
            {/each}
          </div>

          {#if drives.length > 0}
            <div class="space-y-0.5">
              <div class="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-text-3">Drives</div>
              {#each drives as d}
                <button
                  type="button"
                  onclick={() => browse(d)}
                  class="w-full text-left px-2 py-1.5 rounded-lg text-xs font-mono flex items-center gap-2 text-text-2 hover:bg-surface-2 hover:text-text-1 transition-colors"
                >
                  <HardDrive class="w-3.5 h-3.5 shrink-0 opacity-75" />
                  <span>{d}</span>
                </button>
              {/each}
            </div>
          {/if}
        </aside>

        <!-- Folder / File Listing -->
        <div class="flex-1 overflow-y-auto p-2">
          {#if loading}
            <div class="flex items-center justify-center h-full gap-2 text-xs text-text-2">
              <Loader2 class="w-4 h-4 animate-spin text-accent" /> Loading directory...
            </div>
          {:else if error}
            <div class="m-3 p-3 rounded-xl bg-red-500/10 border border-red-500/25 text-xs text-err">{error}</div>
          {:else}
            <div class="space-y-0.5">
              {#each filteredEntries as entry (entry.path)}
                {@const isSelected = selectedEntry?.path === entry.path}
                <button
                  type="button"
                  onclick={() => (selectedEntry = entry)}
                  ondblclick={() => {
                    if (entry.is_dir) {
                      browse(entry.path);
                    } else if (mode === 'file') {
                      onSelect(entry.path);
                      onClose();
                    }
                  }}
                  class="w-full text-left px-3 py-2 rounded-xl flex items-center justify-between gap-2 text-xs transition-colors {isSelected
                    ? 'bg-accent/15 text-accent ring-1 ring-accent/35'
                    : 'text-text-1 hover:bg-surface-2/80'}"
                >
                  <div class="flex items-center gap-2.5 min-w-0">
                    {#if entry.is_git_repo}
                      <FolderGit2 class="w-4 h-4 text-ok shrink-0" />
                    {:else if entry.is_dir}
                      <Folder class="w-4 h-4 text-accent shrink-0" />
                    {:else}
                      <FileCode2 class="w-4 h-4 text-text-3 shrink-0" />
                    {/if}
                    <span class="truncate font-mono text-[12px]">{entry.name}</span>
                  </div>
                  <div class="flex items-center gap-2 shrink-0">
                    {#if entry.is_git_repo}
                      <span class="px-1.5 py-0.5 rounded bg-emerald-500/15 text-ok text-[10px] font-semibold">git repo</span>
                    {:else if entry.size !== null}
                      <span class="font-mono tabular-nums text-[10px] text-text-3">{entry.size.toLocaleString()} B</span>
                    {/if}
                  </div>
                </button>
              {:else}
                <div class="py-12 text-center text-xs text-text-3">No matching {mode === 'file' ? 'files or folders' : 'subfolders'} here.</div>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      <!-- Footer -->
      <div class="flex items-center justify-between gap-3 px-5 py-3 border-t border-border-subtle bg-surface-2/50 shrink-0">
        <div class="text-[11px] font-mono text-text-2 truncate">
          {#if selectedEntry}
            Selected: <strong class="text-text-1">{selectedEntry.path}</strong>
          {:else}
            Current: <strong class="text-text-1">{currentPath}</strong>
          {/if}
        </div>
        <div class="flex items-center gap-2 shrink-0">
          <button type="button" onclick={onClose} class="px-3.5 py-1.5 rounded-xl text-xs text-text-2 hover:bg-surface-3">
            Cancel
          </button>
          <button
            type="button"
            onclick={confirmSelection}
            disabled={mode === 'file' && (!selectedEntry || selectedEntry.is_dir)}
            class="px-4 py-1.5 rounded-xl bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5 hover:brightness-110 disabled:opacity-40"
          >
            <Check class="w-3.5 h-3.5" />
            <span>
              {mode === 'file'
                ? 'Select File'
                : selectedEntry?.is_dir
                  ? `Select "${selectedEntry.name}"`
                  : 'Select Current Folder'}
            </span>
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}
