<script lang="ts">
  import { Puzzle, RefreshCw, Plus, Globe, Cpu, Terminal, Layers, CheckCircle2, FolderSearch } from 'lucide-svelte';
  import { api } from '../api';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import type { PluginKind, PluginManifest } from '../types';

  interface Props {
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { onToast }: Props = $props();

  let plugins = $state<PluginManifest[]>([]);
  let showCreator = $state(false);
  let filePickerOpen = $state(false);

  // New plugin scaffold state
  let newId = $state('custom.my-comparator');
  let newName = $state('My Custom File Comparator');
  let newDesc = $state('Custom comparator plugin built inside wit');
  let newKind = $state<PluginKind>('web');
  let newExtensions = $state('txt, log');
  let newPriority = $state(95);
  let newArgs = $state('{{left}} {{right}}');
  let newEntry = $state(`<!doctype html>
<html>
<body style="background:#0d1321;color:#e2e8f0;font-family:monospace;padding:16px">
  <h3 id="title">Custom Comparator</h3>
  <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
    <pre id="left" style="background:#070b14;padding:12px;border-radius:8px;overflow:auto"></pre>
    <pre id="right" style="background:#070b14;padding:12px;border-radius:8px;overflow:auto"></pre>
  </div>
  <script>
    window.addEventListener('message', (e) => {
      if (e.data?.type !== 'wit:compare') return;
      document.getElementById('title').textContent = e.data.filePath;
      document.getElementById('left').textContent = e.data.leftText;
      document.getElementById('right').textContent = e.data.rightText;
    });
    window.parent.postMessage({ type: 'wit:plugin-ready' }, '*');
  <\/script>
</body>
</html>`);

  async function loadPlugins() {
    try {
      plugins = await api.listPlugins();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  $effect(() => {
    loadPlugins();
  });

  async function toggle(p: PluginManifest) {
    try {
      await api.togglePlugin(p.id, !p.enabled);
      await loadPlugins();
      onToast(`${p.name} ${!p.enabled ? 'enabled' : 'disabled'}`, 'info');
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function createCustom() {
    try {
      const exts = newExtensions
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean);
      const args = newKind === 'cli' ? newArgs.split(/\s+/).filter(Boolean) : [];
      await api.createPlugin({
        id: newId.trim(),
        name: newName.trim(),
        description: newDesc.trim(),
        kind: newKind,
        extensions: exts,
        globs: [],
        priority: Number(newPriority) || 95,
        entry_content_or_cmd: newEntry,
        args,
      });
      showCreator = false;
      onToast(`Created & loaded plugin "${newName}"!`, 'ok');
      await loadPlugins();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }
</script>

<div class="h-full overflow-y-auto bg-surface-0 p-6">
  <div class="max-w-5xl mx-auto space-y-6">
    <!-- Header -->
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h2 class="text-base font-semibold text-text-1 flex items-center gap-2">
          <Puzzle class="w-5 h-5 text-accent" /> File Comparator Plugin System
        </h2>
        <p class="text-xs text-text-2 mt-0.5">
          Extensible multi-tier comparator engine: Built-in Rust, Sandboxed Web UI (<code class="font-mono text-accent">wit-comparator-sdk</code>), Pure-Rust WASM (<code class="font-mono">wasmi</code>), and CLI/JSON-RPC plugins.
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          onclick={async () => {
            plugins = await api.reloadPlugins();
            onToast('Reloaded comparator plugins from disk', 'ok');
          }}
          class="px-3 py-2 rounded-xl bg-surface-1 border border-border-strong text-xs text-text-1 hover:bg-surface-2 flex items-center gap-1.5"
        >
          <RefreshCw class="w-3.5 h-3.5" /> Reload Disk Plugins
        </button>
        <button
          onclick={() => (showCreator = !showCreator)}
          class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5 hover:brightness-110 transition-all shadow-sm shadow-accent/20"
        >
          <Plus class="w-3.5 h-3.5" /> New Comparator Plugin
        </button>
      </div>
    </div>

    <!-- Custom Plugin Creator -->
    {#if showCreator}
      <div class="rounded-2xl border border-accent/40 bg-surface-1 p-5 space-y-4 shadow-xl">
        <div class="flex items-center justify-between">
          <h3 class="text-sm font-semibold text-text-1">Scaffold & Register Custom File Comparator</h3>
          <span class="text-[11px] text-text-2">Saved as <code class="font-mono">wit-plugin.json</code> and immediately active</span>
        </div>

        <div class="grid grid-cols-3 gap-3">
          <div>
            <label for="plg-id" class="block text-[11px] text-text-2 mb-1">Plugin ID</label>
            <input id="plg-id" bind:value={newId} class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
          </div>
          <div>
            <label for="plg-name" class="block text-[11px] text-text-2 mb-1">Display Name</label>
            <input id="plg-name" bind:value={newName} class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs" />
          </div>
          <div>
            <label for="plg-kind" class="block text-[11px] text-text-2 mb-1">Execution Tier</label>
            <select
              id="plg-kind"
              bind:value={newKind}
              onchange={() => {
                if (newKind === 'cli') newEntry = 'difft';
              }}
              class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs"
            >
              <option value="web">Web UI Plugin (Sandboxed HTML/JS)</option>
              <option value="cli">External CLI / JSON-RPC Tool</option>
              <option value="wasm">Sandboxed WASM Module (.wasm)</option>
            </select>
          </div>
        </div>

        <div class="grid grid-cols-3 gap-3">
          <div class="col-span-2">
            <label for="plg-ext" class="block text-[11px] text-text-2 mb-1">Matched File Extensions (comma-separated)</label>
            <input id="plg-ext" bind:value={newExtensions} placeholder="svg, xml, sql, pdf" class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
          </div>
          <div>
            <label for="plg-prio" class="block text-[11px] text-text-2 mb-1">Priority</label>
            <input id="plg-prio" type="number" bind:value={newPriority} class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
          </div>
        </div>

        {#if newKind === 'web'}
          <div>
            <label for="plg-src" class="block text-[11px] text-text-2 mb-1">HTML / JavaScript Comparator Source (<code class="font-mono">index.html</code>)</label>
            <textarea id="plg-src" bind:value={newEntry} rows="10" class="w-full p-3 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono text-text-1"></textarea>
          </div>
        {:else if newKind === 'cli'}
          <div class="grid grid-cols-2 gap-3">
            <div>
              <label for="plg-cmd" class="block text-[11px] text-text-2 mb-1">Executable Command</label>
              <div class="flex items-center gap-1.5">
                <input id="plg-cmd" bind:value={newEntry} placeholder="e.g. difft, python, node" class="flex-1 min-w-0 px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
                <button
                  type="button"
                  onclick={() => (filePickerOpen = true)}
                  title="Browse executable file"
                  class="px-2.5 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs text-text-1 flex items-center gap-1 shrink-0"
                >
                  <FolderSearch class="w-3.5 h-3.5 text-accent" /> Browse
                </button>
              </div>
            </div>
            <div>
              <label for="plg-args" class="block text-[11px] text-text-2 mb-1">Arguments (supports <code class="font-mono">&#123;&#123;left&#125;&#125; &#123;&#123;right&#125;&#125; &#123;&#123;path&#125;&#125;</code>)</label>
              <input id="plg-args" bind:value={newArgs} class="w-full px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
            </div>
          </div>
        {:else}
          <div>
            <label for="plg-wasm" class="block text-[11px] text-text-2 mb-1">WASM file path (<code class="font-mono">.wasm</code>)</label>
            <div class="flex items-center gap-1.5">
              <input id="plg-wasm" bind:value={newEntry} placeholder="comparator.wasm" class="flex-1 px-3 py-1.5 rounded-lg bg-surface-0 border border-border-strong text-xs font-mono" />
              <button
                type="button"
                onclick={() => (filePickerOpen = true)}
                title="Browse WASM module file"
                class="px-2.5 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs text-text-1 flex items-center gap-1 shrink-0"
              >
                <FolderSearch class="w-3.5 h-3.5 text-accent" /> Browse
              </button>
            </div>
          </div>
        {/if}

        <div class="flex justify-end gap-2">
          <button onclick={() => (showCreator = false)} class="px-3.5 py-1.5 rounded-lg text-xs text-text-2 hover:bg-surface-2">Cancel</button>
          <button onclick={createCustom} class="px-4 py-1.5 rounded-lg bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5">
            <CheckCircle2 class="w-3.5 h-3.5" /> Save & Activate Plugin
          </button>
        </div>
      </div>
    {/if}

    <!-- Plugin Cards Grid -->
    <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
      {#each plugins as p}
        <div class="rounded-2xl border border-border-subtle bg-surface-1 wit-card p-4 flex flex-col justify-between gap-3 hover:border-accent/40 transition-all">
          <div class="space-y-2">
            <div class="flex items-start justify-between gap-3">
              <div class="flex items-center gap-2.5">
                <div class="w-9 h-9 rounded-xl flex items-center justify-center shrink-0 {p.kind === 'web'
                  ? 'bg-accent-2/15 text-accent-2'
                  : p.kind === 'wasm'
                    ? 'bg-amber-500/15 text-warn'
                    : p.kind === 'cli'
                      ? 'bg-emerald-500/15 text-ok'
                      : 'bg-accent/15 text-accent'}">
                  {#if p.kind === 'web'}
                    <Globe class="w-4 h-4" />
                  {:else if p.kind === 'wasm'}
                    <Cpu class="w-4 h-4" />
                  {:else if p.kind === 'cli'}
                    <Terminal class="w-4 h-4" />
                  {:else}
                    <Layers class="w-4 h-4" />
                  {/if}
                </div>
                <div>
                  <h3 class="text-xs font-semibold text-text-1">{p.name}</h3>
                  <div class="text-[10px] font-mono text-text-3">{p.id} · v{p.version} · priority {p.priority}</div>
                </div>
              </div>

              <!-- Animated Enable Toggle -->
              <button
                onclick={() => toggle(p)}
                aria-label="Toggle plugin"
                class="relative w-10 h-5 rounded-full transition-colors {p.enabled ? 'bg-accent' : 'bg-surface-3'}"
              >
                <span
                  class="absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white shadow transition-transform {p.enabled
                    ? 'translate-x-5'
                    : 'translate-x-0'}"
                ></span>
              </button>
            </div>

            <p class="text-xs text-text-2 leading-relaxed">{p.description}</p>
          </div>

          <div class="flex flex-wrap gap-1.5 pt-2 border-t border-border-subtle">
            <span class="px-2 py-0.5 rounded-md bg-surface-2 text-[10px] font-semibold uppercase text-text-2">{p.kind}</span>
            {#each p.matchers.extensions.slice(0, 8) as ext}
              <span class="px-1.5 py-0.5 rounded bg-accent/10 text-accent font-mono text-[10px]">.{ext}</span>
            {/each}
            {#each p.matchers.globs as g}
              <span class="px-1.5 py-0.5 rounded bg-accent-2/10 text-accent-2 font-mono text-[10px]">{g}</span>
            {/each}
            {#if p.matchers.match_all}
              <span class="px-1.5 py-0.5 rounded bg-surface-2 text-text-3 font-mono text-[10px]">* (all files)</span>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </div>
</div>

<FileBrowserModal
  open={filePickerOpen}
  mode="file"
  title={newKind === 'wasm' ? 'Select WASM Comparator Module' : 'Select Comparator Executable'}
  initialPath={newEntry}
  onClose={() => (filePickerOpen = false)}
  onSelect={(p) => (newEntry = p)}
/>
