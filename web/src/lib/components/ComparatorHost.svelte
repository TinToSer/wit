<script lang="ts">
  import {
    FileCode2,
    Image,
    Braces,
    Table2,
    Binary,
    Puzzle,
    Columns2,
    Rows2,
    Check,
    Minus,
    Plus,
    Loader2,
    MoveHorizontal,
    History,
    Code2,
  } from 'lucide-svelte';
  import { api } from '../api';
  import { tokenizeLine, syntaxClass } from '../highlight';
  import type { ComparatorOutput, DiffLine, FileDiff, MatchedPlugin } from '../types';

  interface Props {
    repo: string;
    path: string;
    oldPath?: string | null;
    oldRef: string;
    newRef: string;
    stagingMode?: 'unstaged' | 'staged' | null;
    onStagingChanged?: () => void;
    onOpenFileHistory?: (path: string) => void;
  }

  let { repo, path, oldPath = null, oldRef, newRef, stagingMode = null, onStagingChanged, onOpenFileHistory }: Props = $props();

  let syntaxEnabled = $state(true);

  let matchedPlugins = $state<MatchedPlugin[]>([]);
  let activePluginId = $state<string>('builtin.text-diff');
  let fileDiff = $state<FileDiff | null>(null);
  let pluginOutput = $state<ComparatorOutput | null>(null);
  let loading = $state(false);
  let error = $state('');
  let viewLayout = $state<'unified' | 'split'>('unified');
  let selectedLines = $state<Record<number, number[]>>({});

  // Draggable Split-Diff column ratio (percentage for left column)
  let splitRatio = $state(50);
  let splitDragging = $state(false);
  let splitContainerEl = $state<HTMLDivElement | null>(null);

  // Visual Image Diff state + direct pointer dragging on the dividing bar!
  let imageMode = $state<'side' | 'swipe' | 'onion' | 'pixel'>('swipe');
  let swipePct = $state(50);
  let swipeDragging = $state(false);
  let swipeBoxEl = $state<HTMLDivElement | null>(null);
  let onionOpacity = $state(50);
  let pixelCanvasEl = $state<HTMLCanvasElement | null>(null);
  let pixelDiffPct = $state<string | null>(null);

  // Web Plugin iframe ref
  let iframeEl = $state<HTMLIFrameElement | null>(null);
  let leftTextCache = $state('');
  let rightTextCache = $state('');

  let leftBlobUrl = $derived(api.blobUrl(repo, oldRef, oldPath || path));
  let rightBlobUrl = $derived(api.blobUrl(repo, newRef, path));
  let activePlugin = $derived(matchedPlugins.find((p) => p.id === activePluginId) ?? null);

  interface SplitRow {
    left: DiffLine | null;
    right: DiffLine | null;
  }

  function buildSplitRows(lines: DiffLine[]): SplitRow[] {
    const rows: SplitRow[] = [];
    let i = 0;
    while (i < lines.length) {
      if (lines[i].kind === 'context') {
        rows.push({ left: lines[i], right: lines[i] });
        i++;
      } else {
        const dels: DiffLine[] = [];
        const adds: DiffLine[] = [];
        while (i < lines.length && lines[i].kind === 'delete') {
          dels.push(lines[i++]);
        }
        while (i < lines.length && lines[i].kind === 'add') {
          adds.push(lines[i++]);
        }
        const n = Math.max(dels.length, adds.length);
        for (let k = 0; k < n; k++) {
          rows.push({ left: dels[k] ?? null, right: adds[k] ?? null });
        }
      }
    }
    return rows;
  }

  async function loadComparison() {
    if (!repo || !path) return;
    loading = true;
    error = '';
    pluginOutput = null;
    selectedLines = {};

    try {
      const meta = await api.blobMeta(repo, newRef, path).catch(() => null);
      const plugins = await api.matchPlugins(path, meta?.mime_type ?? '', meta?.magic_hex ?? '');
      matchedPlugins = plugins;

      // Always pick the highest-ranked comparator for the newly selected file
      const bestId = plugins.length > 0 ? plugins[0].id : 'builtin.text-diff';
      await runActiveComparator(bestId);
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function runActiveComparator(pluginId: string) {
    activePluginId = pluginId;
    error = '';
    pluginOutput = null;
    loading = true;

    try {
      const plugin = matchedPlugins.find((p) => p.id === pluginId);
      if (pluginId === 'builtin.text-diff') {
        fileDiff = await api.fileDiff({
          repo,
          path,
          old_path: oldPath,
          old_ref: oldRef,
          new_ref: newRef,
        });
      } else if (pluginId === 'builtin.image-diff') {
        pixelDiffPct = null;
      } else if (plugin?.kind === 'web') {
        const [lm, rm] = await Promise.all([
          api.blobMeta(repo, oldRef, oldPath || path).catch(() => ({ text: '' })),
          api.blobMeta(repo, newRef, path).catch(() => ({ text: '' })),
        ]);
        leftTextCache = lm.text ?? '';
        rightTextCache = rm.text ?? '';
        setTimeout(() => pushToWebPlugin(), 150);
      } else {
        pluginOutput = await api.compareWithPlugin({
          repo,
          plugin_id: pluginId,
          path,
          old_path: oldPath,
          old_ref: oldRef,
          new_ref: newRef,
        });
      }
    } catch (e: unknown) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  function pushToWebPlugin() {
    const theme = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
    iframeEl?.contentWindow?.postMessage(
      {
        type: 'wit:compare',
        theme,
        filePath: path,
        leftLabel: oldRef,
        rightLabel: newRef,
        leftText: leftTextCache,
        rightText: rightTextCache,
        leftUrl: leftBlobUrl,
        rightUrl: rightBlobUrl,
      },
      '*'
    );
  }

  $effect(() => {
    const onMsg = (ev: MessageEvent) => {
      if (ev.data?.type === 'wit:plugin-ready') {
        pushToWebPlugin();
      }
    };
    window.addEventListener('message', onMsg);
    return () => window.removeEventListener('message', onMsg);
  });

  $effect(() => {
    void repo;
    void path;
    void oldRef;
    void newRef;
    loadComparison();
  });

  // Direct pointer drag for Image Swipe dividing bar
  function updateSwipeFromClientX(clientX: number) {
    if (!swipeBoxEl) return;
    const rect = swipeBoxEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = ((clientX - rect.left) / rect.width) * 100;
    swipePct = Math.round(Math.max(0, Math.min(100, pct)) * 10) / 10;
  }

  function onSwipePointerDown(e: PointerEvent) {
    e.preventDefault();
    swipeDragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    updateSwipeFromClientX(e.clientX);
  }

  function onSwipePointerMove(e: PointerEvent) {
    if (!swipeDragging) return;
    updateSwipeFromClientX(e.clientX);
  }

  function onSwipePointerUp(e: PointerEvent) {
    if (!swipeDragging) return;
    swipeDragging = false;
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
  }

  // Direct pointer drag for Split-Text center divider bar
  function onSplitDividerDown(e: PointerEvent) {
    e.preventDefault();
    splitDragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
  }

  function onSplitDividerMove(e: PointerEvent) {
    if (!splitDragging || !splitContainerEl) return;
    const rect = splitContainerEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = ((e.clientX - rect.left) / rect.width) * 100;
    splitRatio = Math.max(25, Math.min(75, Math.round(pct * 10) / 10));
  }

  function onSplitDividerUp(e: PointerEvent) {
    if (!splitDragging) return;
    splitDragging = false;
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    document.body.style.cursor = '';
    document.body.style.userSelect = '';
  }

  // Pixel Diff computation on Canvas when imageMode === 'pixel'
  $effect(() => {
    if (activePluginId !== 'builtin.image-diff' || imageMode !== 'pixel' || !pixelCanvasEl) return;
    const canvas = pixelCanvasEl;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const loadImg = (src: string) =>
      new Promise<HTMLImageElement | null>((resolve) => {
        const img = new window.Image();
        img.crossOrigin = 'anonymous';
        img.onload = () => resolve(img);
        img.onerror = () => resolve(null);
        img.src = src;
      });

    Promise.all([loadImg(leftBlobUrl), loadImg(rightBlobUrl)]).then(([imgA, imgB]) => {
      const w = Math.max(imgA?.naturalWidth ?? 0, imgB?.naturalWidth ?? 0);
      const h = Math.max(imgA?.naturalHeight ?? 0, imgB?.naturalHeight ?? 0);
      if (w === 0 || h === 0) return;
      canvas.width = w;
      canvas.height = h;

      const offA = document.createElement('canvas');
      offA.width = w;
      offA.height = h;
      const ctxA = offA.getContext('2d')!;
      if (imgA) ctxA.drawImage(imgA, 0, 0);
      const dataA = ctxA.getImageData(0, 0, w, h).data;

      const offB = document.createElement('canvas');
      offB.width = w;
      offB.height = h;
      const ctxB = offB.getContext('2d')!;
      if (imgB) ctxB.drawImage(imgB, 0, 0);
      const dataB = ctxB.getImageData(0, 0, w, h).data;

      const out = ctx.createImageData(w, h);
      let changed = 0;
      const total = w * h;
      for (let i = 0; i < dataA.length; i += 4) {
        const dr = Math.abs(dataA[i] - dataB[i]);
        const dg = Math.abs(dataA[i + 1] - dataB[i + 1]);
        const db = Math.abs(dataA[i + 2] - dataB[i + 2]);
        const da = Math.abs(dataA[i + 3] - dataB[i + 3]);
        if (dr + dg + db + da > 16) {
          changed++;
          out.data[i] = 244;
          out.data[i + 1] = 63;
          out.data[i + 2] = 94;
          out.data[i + 3] = 255;
        } else {
          // Dimmed grayscale context
          const gray = Math.round((dataB[i] * 0.299 + dataB[i + 1] * 0.587 + dataB[i + 2] * 0.114) * 0.45);
          out.data[i] = gray;
          out.data[i + 1] = gray;
          out.data[i + 2] = gray;
          out.data[i + 3] = dataB[i + 3] || 200;
        }
      }
      ctx.putImageData(out, 0, 0);
      pixelDiffPct = ((changed / total) * 100).toFixed(2);
    });
  });

  function toggleLineSelect(hunkIdx: number, lineIdx: number) {
    const cur = selectedLines[hunkIdx] ?? [];
    if (cur.includes(lineIdx)) {
      selectedLines = { ...selectedLines, [hunkIdx]: cur.filter((x) => x !== lineIdx) };
    } else {
      selectedLines = { ...selectedLines, [hunkIdx]: [...cur, lineIdx] };
    }
  }

  async function applyHunk(hunkIdx: number, linesOnly = false) {
    if (!stagingMode) return;
    const stage = stagingMode === 'unstaged';
    const sel = linesOnly ? selectedLines[hunkIdx] : undefined;
    await api.stageHunk(repo, path, hunkIdx, stage, sel);
    selectedLines = {};
    onStagingChanged?.();
    await runActiveComparator('builtin.text-diff');
  }

  function formatHexByte(b: number | null) {
    return b === null ? '  ' : b.toString(16).toUpperCase().padStart(2, '0');
  }

  function renderWordSpans(content: string, spans?: Array<{ start: number; end: number; changed: boolean }>) {
    if (!spans || spans.length === 0) return [{ text: content, changed: false }];
    return spans.map((s) => ({ text: content.slice(s.start, s.end), changed: s.changed }));
  }
</script>

<div class="flex flex-col h-full bg-surface-0 overflow-hidden">
  <!-- Comparator Toolbar -->
  <div class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2 border-b border-border-subtle bg-surface-1 shrink-0">
    <div class="flex items-center gap-2 min-w-0">
      <span class="font-mono text-xs font-medium text-text-1 truncate" title={path}>{path}</span>
      <span class="text-[11px] font-mono px-1.5 py-0.5 rounded bg-surface-2 text-text-2 shrink-0">
        {oldRef} → {newRef}
      </span>
      {#if fileDiff && activePluginId === 'builtin.text-diff'}
        <span class="text-[11px] font-mono text-emerald-600 dark:text-emerald-400">+{fileDiff.stats.additions}</span>
        <span class="text-[11px] font-mono text-red-600 dark:text-red-400">-{fileDiff.stats.deletions}</span>
      {/if}
    </div>

    <div class="flex items-center gap-2">
      <!-- Comparator Plugin Switcher -->
      <div class="flex items-center gap-1.5 bg-surface-2 border border-border-subtle rounded-lg px-2 py-1">
        <Puzzle class="w-3.5 h-3.5 text-accent" />
        <select
          aria-label="Active file comparator plugin"
          class="bg-transparent text-xs text-text-1 focus:outline-none cursor-pointer pr-1"
          value={activePluginId}
          onchange={(e) => runActiveComparator((e.target as HTMLSelectElement).value)}
        >
          {#each matchedPlugins as p}
            <option value={p.id} class="bg-surface-1 text-text-1">
              {p.name} ({p.kind})
            </option>
          {/each}
        </select>
      </div>

      {#if activePluginId === 'builtin.text-diff'}
        <button
          type="button"
          onclick={() => (syntaxEnabled = !syntaxEnabled)}
          title="Toggle syntax highlighting"
          class="px-2 py-1 rounded-lg border text-[11px] flex items-center gap-1 transition-colors {syntaxEnabled
            ? 'bg-accent/14 border-accent/35 text-accent'
            : 'bg-surface-2 border-border-subtle text-text-2 hover:text-text-1'}"
        >
          <Code2 class="w-3 h-3" /> Syntax
        </button>
        <div class="flex rounded-lg bg-surface-2 border border-border-subtle p-0.5">
          <button
            onclick={() => (viewLayout = 'unified')}
            class="px-2 py-1 rounded-md text-[11px] flex items-center gap-1 transition-colors {viewLayout === 'unified'
              ? 'bg-surface-1 text-accent shadow-xs'
              : 'text-text-2 hover:text-text-1'}"
          >
            <Rows2 class="w-3 h-3" /> Unified
          </button>
          <button
            onclick={() => (viewLayout = 'split')}
            class="px-2 py-1 rounded-md text-[11px] flex items-center gap-1 transition-colors {viewLayout === 'split'
              ? 'bg-surface-1 text-accent shadow-xs'
              : 'text-text-2 hover:text-text-1'}"
          >
            <Columns2 class="w-3 h-3" /> Split
          </button>
        </div>
      {/if}
      {#if onOpenFileHistory}
        <button
          type="button"
          onclick={() => onOpenFileHistory(path)}
          title="View file history timeline"
          class="px-2 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-subtle text-[11px] text-text-2 hover:text-accent flex items-center gap-1 transition-colors"
        >
          <History class="w-3 h-3" /> History
        </button>
      {/if}
    </div>
  </div>

  <!-- Comparator Viewport -->
  <div class="flex-1 overflow-auto relative">
    {#if loading}
      <div class="flex items-center justify-center h-40 gap-2 text-text-2 text-xs">
        <Loader2 class="w-4 h-4 animate-spin text-accent" />
        <span>Running comparator...</span>
      </div>
    {:else if error}
      <div class="m-4 p-4 rounded-xl bg-red-500/10 border border-red-500/25 text-xs text-red-600 dark:text-red-400">
        {error}
      </div>
    {:else if activePluginId === 'builtin.text-diff' && fileDiff}
      {#if fileDiff.is_binary}
        <div class="p-8 text-center space-y-3">
          <Binary class="w-8 h-8 mx-auto text-text-3" />
          <p class="text-sm text-text-1 font-medium">Binary file ({fileDiff.mime_type})</p>
          <p class="text-xs text-text-2">{fileDiff.old_size.toLocaleString()} B → {fileDiff.new_size.toLocaleString()} B</p>
          <button
            onclick={() => runActiveComparator('builtin.hex-diff')}
            class="px-3.5 py-1.5 rounded-lg bg-accent/15 text-accent text-xs font-medium hover:bg-accent/25 transition-colors"
          >
            Open in Binary Hex Comparator
          </button>
        </div>
      {:else if fileDiff.hunks.length === 0}
        <div class="p-8 text-center text-xs text-text-2">No textual differences detected.</div>
      {:else}
        <div bind:this={splitContainerEl} class="font-mono text-[12px] leading-5 relative">
          {#each fileDiff.hunks as hunk}
            <div class="sticky top-0 z-10 flex items-center justify-between px-3 py-1 bg-surface-2/95 border-y border-border-subtle text-[11px] text-accent">
              <span>{hunk.header}</span>
              {#if stagingMode}
                <div class="flex items-center gap-1.5">
                  {#if (selectedLines[hunk.index]?.length ?? 0) > 0}
                    <button
                      onclick={() => applyHunk(hunk.index, true)}
                      class="px-2 py-0.5 rounded bg-accent-2/20 text-accent-2 hover:bg-accent-2/30 font-sans font-medium flex items-center gap-1"
                    >
                      <Check class="w-3 h-3" />
                      {stagingMode === 'unstaged' ? 'Stage' : 'Unstage'} {selectedLines[hunk.index].length} line(s)
                    </button>
                  {/if}
                  <button
                    onclick={() => applyHunk(hunk.index, false)}
                    class="px-2 py-0.5 rounded bg-accent/20 text-accent hover:bg-accent/30 font-sans font-medium flex items-center gap-1"
                  >
                    {#if stagingMode === 'unstaged'}
                      <Plus class="w-3 h-3" /> Stage Hunk
                    {:else}
                      <Minus class="w-3 h-3" /> Unstage Hunk
                    {/if}
                  </button>
                </div>
              {/if}
            </div>

            {#if viewLayout === 'unified'}
              <div>
                {#each hunk.lines as line, lIdx}
                  {@const isSelected = selectedLines[hunk.index]?.includes(lIdx) ?? false}
                  <div
                    class="flex hover:brightness-105 transition-colors {line.kind === 'add'
                      ? 'wit-diff-add'
                      : line.kind === 'delete'
                        ? 'wit-diff-del'
                        : 'text-text-1'} {isSelected ? 'ring-1 ring-inset ring-accent' : ''}"
                  >
                    {#if stagingMode && line.kind !== 'context'}
                      <button
                        type="button"
                        onclick={() => toggleLineSelect(hunk.index, lIdx)}
                        title="Select line for partial staging"
                        class="w-6 shrink-0 flex items-center justify-center text-[10px] border-r border-border-subtle hover:bg-accent/20 {isSelected
                          ? 'bg-accent text-slate-950 font-bold'
                          : 'text-text-3'}"
                      >
                        {isSelected ? '✓' : '·'}
                      </button>
                    {:else if stagingMode}
                      <span class="w-6 shrink-0 border-r border-border-subtle"></span>
                    {/if}
                    <span class="w-11 shrink-0 text-right pr-2 select-none text-text-3 text-[11px]">
                      {line.old_line ?? ''}
                    </span>
                    <span class="w-11 shrink-0 text-right pr-2 select-none text-text-3 text-[11px] border-r border-border-subtle">
                      {line.new_line ?? ''}
                    </span>
                    <span class="w-5 shrink-0 text-center select-none font-bold {line.kind === 'add'
                      ? 'text-emerald-600 dark:text-emerald-400'
                      : line.kind === 'delete'
                        ? 'text-red-600 dark:text-red-400'
                        : 'text-text-3'}">
                      {line.kind === 'add' ? '+' : line.kind === 'delete' ? '-' : ' '}
                    </span>
                    <pre class="flex-1 whitespace-pre-wrap break-all pr-3 m-0">{#each renderWordSpans(line.content, line.word_spans) as seg}{#if seg.changed}<span class={line.kind === 'add' ? 'wit-diff-add-hl' : 'wit-diff-del-hl'}>{seg.text}</span>{:else if syntaxEnabled}{#each tokenizeLine(seg.text, path) as tok}<span class={syntaxClass(tok.kind)}>{tok.text}</span>{/each}{:else}{seg.text}{/if}{/each}</pre>
                  </div>
                {/each}
              </div>
            {:else}
              <!-- Synchronized Side-by-Side Split View with Draggable Center Divider -->
              {@const splitRows = buildSplitRows(hunk.lines)}
              <div class="relative">
                {#each splitRows as row}
                  <div class="grid" style="grid-template-columns: {splitRatio}% {100 - splitRatio}%;">
                    <div
                      class="flex border-r border-border-subtle min-w-0 {row.left?.kind === 'delete'
                        ? 'wit-diff-del'
                        : row.left
                          ? 'text-text-1'
                          : 'bg-surface-2/40'}"
                    >
                      <span class="w-10 shrink-0 text-right pr-2 text-text-3 text-[11px] select-none border-r border-border-subtle/50">
                        {row.left?.old_line ?? ''}
                      </span>
                      <pre class="flex-1 whitespace-pre-wrap break-all px-2 m-0 min-h-[20px]">{#if row.left}{#each renderWordSpans(row.left.content, row.left.word_spans) as seg}{#if seg.changed}<span class="wit-diff-del-hl">{seg.text}</span>{:else if syntaxEnabled}{#each tokenizeLine(seg.text, path) as tok}<span class={syntaxClass(tok.kind)}>{tok.text}</span>{/each}{:else}{seg.text}{/if}{/each}{/if}</pre>
                    </div>
                    <div
                      class="flex min-w-0 {row.right?.kind === 'add'
                        ? 'wit-diff-add'
                        : row.right
                          ? 'text-text-1'
                          : 'bg-surface-2/40'}"
                    >
                      <span class="w-10 shrink-0 text-right pr-2 text-text-3 text-[11px] select-none border-r border-border-subtle/50">
                        {row.right?.new_line ?? ''}
                      </span>
                      <pre class="flex-1 whitespace-pre-wrap break-all px-2 m-0 min-h-[20px]">{#if row.right}{#each renderWordSpans(row.right.content, row.right.word_spans) as seg}{#if seg.changed}<span class="wit-diff-add-hl">{seg.text}</span>{:else if syntaxEnabled}{#each tokenizeLine(seg.text, path) as tok}<span class={syntaxClass(tok.kind)}>{tok.text}</span>{/each}{:else}{seg.text}{/if}{/each}{/if}</pre>
                    </div>
                  </div>
                {/each}

                <!-- Draggable vertical center divider -->
                <div
                  role="slider"
                  aria-orientation="horizontal"
                  aria-label="Resize split diff columns"
                  aria-valuemin={25}
                  aria-valuemax={75}
                  aria-valuenow={Math.round(splitRatio)}
                  tabindex="0"
                  title="Drag left/right to resize diff columns · Double-click to reset 50/50"
                  style="left: calc({splitRatio}% - 4px);"
                  onpointerdown={onSplitDividerDown}
                  onpointermove={onSplitDividerMove}
                  onpointerup={onSplitDividerUp}
                  onpointercancel={onSplitDividerUp}
                  ondblclick={() => (splitRatio = 50)}
                  onkeydown={(e) => {
                    if (e.key === 'ArrowLeft') splitRatio = Math.max(25, splitRatio - 3);
                    if (e.key === 'ArrowRight') splitRatio = Math.min(75, splitRatio + 3);
                  }}
                  class="absolute top-0 bottom-0 w-2 z-20 cursor-col-resize touch-none group flex justify-center"
                >
                  <div class="w-[2px] h-full transition-colors {splitDragging ? 'bg-accent' : 'bg-transparent group-hover:bg-accent/70'}"></div>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    {:else if activePluginId === 'builtin.image-diff'}
      <!-- Built-in Visual Image Comparator with Directly Draggable Swipe Handle + Pixel Diff -->
      <div class="p-4 space-y-4">
        <div class="flex flex-wrap items-center justify-between gap-2 bg-surface-1 border border-border-subtle rounded-xl px-4 py-2.5">
          <div class="flex items-center gap-2 text-xs text-text-2">
            <Image class="w-4 h-4 text-accent" />
            <span class="font-medium text-text-1">Visual Image Comparator</span>
            {#if imageMode === 'pixel' && pixelDiffPct !== null}
              <span class="px-2 py-0.5 rounded-full bg-rose-500/15 text-rose-500 dark:text-rose-400 font-mono text-[11px]">
                {pixelDiffPct}% pixels changed
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-1 bg-surface-2 rounded-lg p-0.5">
            {#each [
              { id: 'swipe' as const, label: 'Swipe Slider' },
              { id: 'side' as const, label: 'Side by Side' },
              { id: 'onion' as const, label: 'Onion Skin' },
              { id: 'pixel' as const, label: 'Pixel Diff' },
            ] as m}
              <button
                onclick={() => (imageMode = m.id)}
                class="px-2.5 py-1 rounded-md text-xs font-medium transition-colors {imageMode === m.id
                  ? 'bg-accent text-on-accent'
                  : 'text-text-2 hover:text-text-1'}"
              >
                {m.label}
              </button>
            {/each}
          </div>
        </div>

        {#if imageMode === 'side'}
          <div class="grid grid-cols-2 gap-4">
            <div class="rounded-xl border border-border-subtle bg-surface-1 p-3 space-y-2">
              <div class="text-[11px] font-mono text-red-600 dark:text-red-400">Before ({oldRef})</div>
              <img src={leftBlobUrl} alt="Before" class="max-h-[60vh] mx-auto rounded-lg object-contain bg-surface-2" />
            </div>
            <div class="rounded-xl border border-border-subtle bg-surface-1 p-3 space-y-2">
              <div class="text-[11px] font-mono text-emerald-600 dark:text-emerald-400">After ({newRef})</div>
              <img src={rightBlobUrl} alt="After" class="max-h-[60vh] mx-auto rounded-lg object-contain bg-surface-2" />
            </div>
          </div>
        {:else if imageMode === 'swipe'}
          <div class="space-y-3">
            <!-- Directly draggable image swipe viewport -->
            <div
              bind:this={swipeBoxEl}
              role="slider"
              aria-label="Drag divider bar left or right to compare before and after images"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(swipePct)}
              tabindex="0"
              onpointerdown={onSwipePointerDown}
              onpointermove={onSwipePointerMove}
              onpointerup={onSwipePointerUp}
              onpointercancel={onSwipePointerUp}
              onkeydown={(e) => {
                if (e.key === 'ArrowLeft') swipePct = Math.max(0, swipePct - 2);
                if (e.key === 'ArrowRight') swipePct = Math.min(100, swipePct + 2);
              }}
              class="relative mx-auto max-w-3xl overflow-hidden rounded-xl border border-border-strong bg-surface-1 select-none touch-none cursor-ew-resize"
            >
              <img src={rightBlobUrl} alt="After" draggable="false" class="block w-full max-h-[62vh] object-contain pointer-events-none" />
              <div
                class="absolute inset-0 overflow-hidden pointer-events-none"
                style="clip-path: inset(0 {100 - swipePct}% 0 0);"
              >
                <img src={leftBlobUrl} alt="Before" draggable="false" class="block w-full h-full object-contain" />
              </div>

              <!-- Corner labels -->
              <span class="absolute top-3 left-3 px-2 py-0.5 rounded-md bg-black/65 text-white text-[10px] font-mono pointer-events-none">
                Before ({oldRef})
              </span>
              <span class="absolute top-3 right-3 px-2 py-0.5 rounded-md bg-black/65 text-white text-[10px] font-mono pointer-events-none">
                After ({newRef})
              </span>

              <!-- Glowing Draggable Divider Bar + Center Handle -->
              <div
                class="absolute top-0 bottom-0 w-0.5 bg-accent shadow-[0_0_14px_rgba(56,189,248,0.95)] pointer-events-none"
                style="left: {swipePct}%"
              >
                <div
                  class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-9 h-9 rounded-full bg-accent text-on-accent shadow-lg flex items-center justify-center transition-transform {swipeDragging
                    ? 'scale-110'
                    : ''}"
                >
                  <MoveHorizontal class="w-4 h-4" />
                </div>
              </div>
            </div>
            <div class="max-w-md mx-auto flex items-center gap-3 text-xs text-text-2">
              <span>Before</span>
              <input type="range" min="0" max="100" step="0.5" bind:value={swipePct} class="flex-1 accent-accent cursor-pointer" />
              <span>After</span>
            </div>
          </div>
        {:else if imageMode === 'onion'}
          <div class="space-y-3">
            <div class="relative mx-auto max-w-3xl overflow-hidden rounded-xl border border-border-strong bg-surface-1">
              <img src={leftBlobUrl} alt="Before" class="block w-full max-h-[62vh] object-contain" />
              <img
                src={rightBlobUrl}
                alt="After"
                class="absolute inset-0 w-full h-full object-contain"
                style="opacity: {onionOpacity / 100}"
              />
            </div>
            <div class="max-w-md mx-auto flex items-center gap-3 text-xs text-text-2">
              <span>Before (0%)</span>
              <input type="range" min="0" max="100" bind:value={onionOpacity} class="flex-1 accent-accent cursor-pointer" />
              <span>After ({onionOpacity}%)</span>
            </div>
          </div>
        {:else}
          <div class="mx-auto max-w-3xl rounded-xl border border-border-strong bg-surface-1 p-3 text-center">
            <canvas bind:this={pixelCanvasEl} class="max-w-full max-h-[62vh] mx-auto rounded-lg"></canvas>
            <p class="text-[11px] text-text-2 mt-2">Changed pixels highlighted in neon rose against dimmed grayscale baseline.</p>
          </div>
        {/if}
      </div>
    {:else if activePlugin?.kind === 'web' && activePlugin.web_entry_url}
      <iframe
        bind:this={iframeEl}
        src={activePlugin.web_entry_url}
        title={activePlugin.name}
        sandbox="allow-scripts"
        class="w-full h-full border-0 bg-surface-0"
      ></iframe>
    {:else if pluginOutput}
      {#if pluginOutput.format === 'semantic_tree'}
        <div class="p-4 space-y-3">
          <div class="flex items-center gap-2 text-xs text-accent bg-accent/10 border border-accent/20 rounded-xl px-3.5 py-2.5">
            <Braces class="w-4 h-4 shrink-0" />
            <span>{pluginOutput.summary}</span>
          </div>
          <div class="rounded-xl border border-border-subtle overflow-hidden">
            <table class="w-full text-left text-xs font-mono">
              <thead class="bg-surface-2 text-text-2">
                <tr>
                  <th class="px-3 py-2">Path</th>
                  <th class="px-3 py-2 w-24">Change</th>
                  <th class="px-3 py-2">Before</th>
                  <th class="px-3 py-2">After</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-border-subtle">
                {#each pluginOutput.entries as entry}
                  <tr class="hover:bg-surface-2/50">
                    <td class="px-3 py-2 text-accent">{entry.path}</td>
                    <td class="px-3 py-2">
                      <span
                        class="px-1.5 py-0.5 rounded text-[10px] font-semibold uppercase {entry.kind === 'added'
                          ? 'bg-emerald-500/20 text-emerald-700 dark:text-emerald-400'
                          : entry.kind === 'removed'
                            ? 'bg-red-500/20 text-red-700 dark:text-red-400'
                            : 'bg-amber-500/20 text-amber-700 dark:text-amber-400'}"
                      >
                        {entry.kind}
                      </span>
                    </td>
                    <td class="px-3 py-2 text-red-700 dark:text-red-300 break-all">{entry.left_value !== undefined ? JSON.stringify(entry.left_value) : '—'}</td>
                    <td class="px-3 py-2 text-emerald-700 dark:text-emerald-300 break-all">{entry.right_value !== undefined ? JSON.stringify(entry.right_value) : '—'}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {:else if pluginOutput.format === 'table'}
        <div class="p-4 space-y-3">
          <div class="flex items-center gap-2 text-xs text-text-2">
            <Table2 class="w-4 h-4 text-accent" />
            <span>CSV / TSV Table Comparator ({pluginOutput.rows.length} rows)</span>
          </div>
          <div class="overflow-x-auto rounded-xl border border-border-subtle">
            <table class="w-full text-xs font-mono">
              <thead class="bg-surface-2 text-text-2">
                <tr>
                  <th class="px-2.5 py-2 text-left">#</th>
                  {#each pluginOutput.headers as h}
                    <th class="px-2.5 py-2 text-left">{h}</th>
                  {/each}
                </tr>
              </thead>
              <tbody class="divide-y divide-border-subtle">
                {#each pluginOutput.rows as row}
                  <tr class={row.kind === 'added' ? 'bg-emerald-500/10' : row.kind === 'removed' ? 'bg-red-500/10' : ''}>
                    <td class="px-2.5 py-1.5 text-text-3">{row.row_index}</td>
                    {#each pluginOutput.headers as _, cIdx}
                      {@const changed = row.changed_cols.includes(cIdx)}
                      <td class="px-2.5 py-1.5 {changed ? 'bg-amber-500/15' : ''}">
                        {#if changed}
                          <span class="line-through text-red-600 dark:text-red-400 mr-1.5">{row.left_cells[cIdx] ?? ''}</span>
                          <span class="text-emerald-600 dark:text-emerald-400">{row.right_cells[cIdx] ?? ''}</span>
                        {:else}
                          {row.right_cells[cIdx] ?? row.left_cells[cIdx] ?? ''}
                        {/if}
                      </td>
                    {/each}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {:else if pluginOutput.format === 'hex'}
        <div class="p-4 space-y-3 font-mono text-xs">
          <div class="flex items-center justify-between bg-surface-1 border border-border-subtle rounded-xl px-3.5 py-2 text-text-2">
            <span>Left: {pluginOutput.left_size} B · Right: {pluginOutput.right_size} B</span>
            <span class="text-amber-600 dark:text-amber-400">{pluginOutput.diff_byte_count} differing byte(s)</span>
          </div>
          <div class="rounded-xl border border-border-subtle overflow-x-auto bg-surface-1 p-2">
            {#each pluginOutput.rows as row}
              <div class="flex gap-4 py-0.5 hover:bg-surface-2/60 px-2 rounded">
                <span class="text-text-3 w-16 shrink-0">{row.offset.toString(16).padStart(8, '0')}</span>
                <div class="flex gap-1">
                  {#each row.left_hex as b, i}
                    <span class={row.changed_indices.includes(i) ? 'text-red-600 dark:text-red-400 bg-red-500/15 px-0.5 rounded' : 'text-text-2'}>
                      {formatHexByte(b)}
                    </span>
                  {/each}
                </div>
                <span class="text-text-3">|</span>
                <div class="flex gap-1">
                  {#each row.right_hex as b, i}
                    <span class={row.changed_indices.includes(i) ? 'text-emerald-600 dark:text-emerald-400 bg-emerald-500/15 px-0.5 rounded' : 'text-text-2'}>
                      {formatHexByte(b)}
                    </span>
                  {/each}
                </div>
              </div>
            {/each}
          </div>
        </div>
      {:else if pluginOutput.format === 'html'}
        <div class="p-4 space-y-2">
          <div class="text-xs text-text-2">{pluginOutput.summary}</div>
          <iframe
            srcdoc={pluginOutput.html}
            title="Plugin HTML Output"
            sandbox=""
            class="w-full h-[65vh] rounded-xl border border-border-subtle bg-surface-1"
          ></iframe>
        </div>
      {:else if pluginOutput.format === 'structured_json'}
        <div class="p-4 space-y-2">
          <div class="text-xs text-accent">{pluginOutput.summary}</div>
          <pre class="p-4 rounded-xl bg-surface-1 border border-border-subtle text-xs font-mono overflow-auto">{JSON.stringify(pluginOutput.data, null, 2)}</pre>
        </div>
      {/if}
    {:else}
      <div class="flex items-center justify-center h-40 text-xs text-text-3">
        <FileCode2 class="w-4 h-4 mr-2" /> Select a file to compare
      </div>
    {/if}
  </div>
</div>
