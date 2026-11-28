<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { X } from 'lucide-svelte';

  interface Props {
    open: boolean;
    title: string;
    label: string;
    placeholder?: string;
    confirmLabel?: string;
    initialValue?: string;
    onClose: () => void;
    onConfirm: (value: string) => void;
  }

  let {
    open,
    title,
    label,
    placeholder = '',
    confirmLabel = 'Confirm',
    initialValue = '',
    onClose,
    onConfirm,
  }: Props = $props();

  let value = $state('');

  $effect(() => {
    if (open) value = initialValue;
  });

  function submit() {
    if (!value.trim()) return;
    onConfirm(value.trim());
    onClose();
  }
</script>

{#if open}
  <div
    role="dialog"
    aria-modal="true"
    aria-label={title}
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 wit-glass p-4"
    transition:fade={{ duration: 120 }}
  >
    <button type="button" aria-label="Close modal" onclick={onClose} class="fixed inset-0 cursor-default"></button>
    <div
      class="relative z-10 w-full max-w-md rounded-2xl bg-surface-1 border border-border-strong shadow-2xl overflow-hidden wit-card"
      transition:scale={{ duration: 150, start: 0.96, easing: cubicOut }}
    >
      <div class="flex items-center justify-between px-5 py-3 border-b border-border-subtle bg-surface-2/60">
        <h3 class="text-sm font-semibold text-text-1">{title}</h3>
        <button type="button" onclick={onClose} class="p-1 rounded-lg hover:bg-surface-3 text-text-2">
          <X class="w-4 h-4" />
        </button>
      </div>
      <div class="p-5 space-y-2">
        <label for="input-action-field" class="block text-xs font-medium text-text-2">{label}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          id="input-action-field"
          autofocus
          bind:value
          {placeholder}
          onkeydown={(e) => {
            if (e.key === 'Enter') submit();
            if (e.key === 'Escape') onClose();
          }}
          class="w-full px-3.5 py-2 rounded-xl bg-surface-0 border border-border-strong font-mono text-xs text-text-1 focus:outline-none focus:border-accent"
        />
      </div>
      <div class="flex justify-end gap-2 px-5 py-3 border-t border-border-subtle bg-surface-2/40">
        <button type="button" onclick={onClose} class="px-3.5 py-1.5 rounded-xl text-xs text-text-2 hover:bg-surface-3">Cancel</button>
        <button
          type="button"
          onclick={submit}
          disabled={!value.trim()}
          class="px-4 py-1.5 rounded-xl bg-accent text-on-accent font-semibold text-xs disabled:opacity-40"
        >
          {confirmLabel}
        </button>
      </div>
    </div>
  </div>
{/if}
