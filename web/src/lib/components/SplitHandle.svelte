<script lang="ts">
  interface Props {
    /** Current size in pixels of the panel to the left */
    size: number;
    min?: number;
    max?: number;
    defaultSize?: number;
    onResize: (nextSize: number) => void;
    label?: string;
  }

  let {
    size,
    min = 200,
    max = 900,
    defaultSize = 420,
    onResize,
    label = 'Resize panels',
  }: Props = $props();

  let dragging = $state(false);
  let startX = 0;
  let startSize = 0;

  function onPointerDown(e: PointerEvent) {
    e.preventDefault();
    dragging = true;
    startX = e.clientX;
    startSize = size;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const delta = e.clientX - startX;
    const next = Math.max(min, Math.min(max, Math.round(startSize + delta)));
    onResize(next);
  }

  function onPointerUp(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    document.body.style.cursor = '';
    document.body.style.userSelect = '';
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') {
      e.preventDefault();
      onResize(Math.max(min, size - 24));
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      onResize(Math.min(max, size + 24));
    } else if (e.key === 'Home') {
      e.preventDefault();
      onResize(defaultSize);
    }
  }
</script>

<!-- Full-screen transparent shield while dragging so iframes cannot steal pointer events -->
{#if dragging}
  <div class="fixed inset-0 z-50 cursor-col-resize"></div>
{/if}

<div
  role="slider"
  aria-orientation="horizontal"
  aria-label={label}
  aria-valuenow={size}
  aria-valuemin={min}
  aria-valuemax={max}
  tabindex="0"
  title="Drag left/right to resize · Double-click to reset"
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerUp}
  ondblclick={() => onResize(defaultSize)}
  onkeydown={onKeyDown}
  class="group relative w-2 -mx-[3px] shrink-0 z-20 cursor-col-resize select-none touch-none flex items-center justify-center focus:outline-none"
>
  <!-- Center divider line -->
  <div
    class="h-full w-[2px] transition-all duration-150 {dragging
      ? 'bg-accent shadow-[0_0_12px_rgba(56,189,248,0.85)] w-[3px]'
      : 'bg-border-subtle group-hover:bg-accent/80 group-focus:bg-accent'}"
  ></div>

  <!-- Interactive grip pill -->
  <div
    class="absolute top-1/2 -translate-y-1/2 flex flex-col gap-1 px-0.5 py-2 rounded-full transition-all duration-150 {dragging
      ? 'bg-accent text-slate-950 scale-110 opacity-100 shadow-lg'
      : 'bg-surface-2 border border-border-strong opacity-0 group-hover:opacity-100 group-focus:opacity-100'}"
  >
    <span class="w-1 h-1 rounded-full {dragging ? 'bg-slate-950' : 'bg-accent'}"></span>
    <span class="w-1 h-1 rounded-full {dragging ? 'bg-slate-950' : 'bg-accent'}"></span>
    <span class="w-1 h-1 rounded-full {dragging ? 'bg-slate-950' : 'bg-accent'}"></span>
  </div>
</div>
