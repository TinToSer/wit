<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { Command, Search } from 'lucide-svelte';

  export interface PaletteItem {
    id: string;
    label: string;
    hint?: string;
    action: () => void;
  }

  interface Props {
    open: boolean;
    items: PaletteItem[];
    onClose: () => void;
  }

  let { open, items, onClose }: Props = $props();
  let query = $state('');

  let filtered = $derived(
    query.trim()
      ? items.filter((i) => i.label.toLowerCase().includes(query.toLowerCase()) || i.hint?.toLowerCase().includes(query.toLowerCase()))
      : items
  );

  $effect(() => {
    if (open) query = '';
  });
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label="Command Palette"
    class="fixed inset-0 z-50 flex items-start justify-center pt-[14vh] bg-black/55 wit-glass p-4"
    transition:fade={{ duration: 120 }}
  >
    <button type="button" aria-label="Close command palette" onclick={onClose} class="fixed inset-0 cursor-default"></button>
    <div
      class="relative z-10 w-full max-w-lg rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden"
      transition:scale={{ duration: 150, start: 0.96 }}
    >
      <div class="flex items-center gap-2.5 px-4 py-3 border-b border-border-subtle">
        <Search class="w-4 h-4 text-accent" />
        <!-- svelte-ignore a11y_autofocus -->
        <input
          autofocus
          bind:value={query}
          onkeydown={(e) => {
            if (e.key === 'Escape') onClose();
            if (e.key === 'Enter' && filtered[0]) {
              filtered[0].action();
              onClose();
            }
          }}
          placeholder="Type a Git command, view, or macro..."
          class="flex-1 bg-transparent text-sm text-text-1 placeholder:text-text-3 focus:outline-none"
        />
        <kbd class="px-1.5 py-0.5 rounded bg-surface-2 text-[10px] font-mono text-text-3">ESC</kbd>
      </div>

      <div class="max-h-80 overflow-y-auto p-2 space-y-0.5">
        {#each filtered as item}
          <button
            onclick={() => {
              item.action();
              onClose();
            }}
            class="w-full flex items-center justify-between px-3 py-2 rounded-xl text-left text-xs hover:bg-accent/12 hover:text-accent transition-colors"
          >
            <span class="flex items-center gap-2 font-medium">
              <Command class="w-3.5 h-3.5 opacity-60" /> {item.label}
            </span>
            {#if item.hint}
              <span class="text-[11px] font-mono text-text-3">{item.hint}</span>
            {/if}
          </button>
        {:else}
          <div class="p-6 text-center text-xs text-text-3">No matching commands</div>
        {/each}
      </div>
    </div>
  </div>
{/if}
