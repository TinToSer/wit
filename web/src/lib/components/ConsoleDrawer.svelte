<script lang="ts">
  import { slide } from 'svelte/transition';
  import { Terminal, X, Play, Trash2, CheckCircle2, XCircle, Loader2 } from 'lucide-svelte';
  import { api } from '../api';
  import type { GitCommandLogEvent } from '../types';

  interface Props {
    open: boolean;
    repo: string;
    liveLogs: GitCommandLogEvent[];
    onClose: () => void;
    onRepoMutated: () => void;
  }

  let { open, repo, liveLogs, onClose, onRepoMutated }: Props = $props();

  let cmdInput = $state('');
  let running = $state(false);
  let history = $state<string[]>([]);
  let histCursor = $state(-1);
  let outputs = $state<
    Array<{ id: number; command: string; stdout: string; stderr: string; exit_code: number; duration_ms: number }>
  >([]);
  let nextId = 1;

  const PRESETS = [
    'status -sb',
    'log --oneline --decorate -n 10',
    'branch -vv',
    'remote -v',
    'shortlog -sn',
    'config --list --local',
  ];

  function tokenizeArgs(raw: string): string[] {
    const out: string[] = [];
    let cur = '';
    let quote: '"' | "'" | null = null;
    for (let i = 0; i < raw.length; i++) {
      const ch = raw[i];
      if (quote) {
        if (ch === quote) quote = null;
        else cur += ch;
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (/\s/.test(ch)) {
        if (cur) {
          out.push(cur);
          cur = '';
        }
      } else {
        cur += ch;
      }
    }
    if (cur) out.push(cur);
    if (out[0]?.toLowerCase() === 'git') out.shift();
    return out;
  }

  async function runCmd(override?: string) {
    const raw = (override ?? cmdInput).trim();
    if (!raw || !repo) return;
    const args = tokenizeArgs(raw);
    if (args.length === 0) return;

    running = true;
    history = [raw, ...history.filter((x) => x !== raw)].slice(0, 40);
    histCursor = -1;
    if (!override) cmdInput = '';

    try {
      const res = await api.execSafeGit(repo, args);
      outputs = [
        {
          id: nextId++,
          command: res.command,
          stdout: res.stdout,
          stderr: res.stderr,
          exit_code: res.exit_code,
          duration_ms: res.duration_ms,
        },
        ...outputs,
      ].slice(0, 30);

      // Refresh UI state if the command could have mutated the repo
      const mutating = ['checkout', 'switch', 'branch', 'tag', 'commit', 'merge', 'rebase', 'reset', 'stash', 'pull', 'fetch', 'add', 'rm', 'mv', 'cherry-pick', 'revert'];
      if (mutating.includes(args[0])) {
        onRepoMutated();
      }
    } catch (e: unknown) {
      outputs = [
        {
          id: nextId++,
          command: `git ${args.join(' ')}`,
          stdout: '',
          stderr: e instanceof Error ? e.message : String(e),
          exit_code: 1,
          duration_ms: 0,
        },
        ...outputs,
      ];
    } finally {
      running = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      runCmd();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (history.length > 0) {
        histCursor = Math.min(history.length - 1, histCursor + 1);
        cmdInput = history[histCursor];
      }
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (histCursor > 0) {
        histCursor--;
        cmdInput = history[histCursor];
      } else {
        histCursor = -1;
        cmdInput = '';
      }
    }
  }
</script>

{#if open}
  <section
    transition:slide={{ duration: 180 }}
    aria-label="Git Command Console"
    class="h-64 shrink-0 border-t border-border-strong bg-surface-1 flex flex-col overflow-hidden"
  >
    <!-- Drawer Header -->
    <div class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-1.5 border-b border-border-subtle bg-surface-2/60 shrink-0">
      <div class="flex items-center gap-2 text-xs font-semibold text-text-1">
        <Terminal class="w-3.5 h-3.5 text-accent" />
        <span>Git Console</span>
        <span class="text-[10px] font-mono text-text-3">(Safe argv · Zero shell injection)</span>
      </div>

      <div class="flex items-center gap-1.5 overflow-x-auto">
        {#each PRESETS as p}
          <button
            type="button"
            onclick={() => runCmd(p)}
            class="px-2 py-0.5 rounded-md bg-surface-1 border border-border-subtle hover:border-accent/40 text-[10px] font-mono text-text-2 hover:text-accent shrink-0"
          >
            git {p}
          </button>
        {/each}
        <button
          type="button"
          onclick={() => (outputs = [])}
          title="Clear console output"
          class="p-1 rounded-lg hover:bg-surface-3 text-text-3 hover:text-text-1"
        >
          <Trash2 class="w-3.5 h-3.5" />
        </button>
        <button type="button" onclick={onClose} title="Close console (Ctrl+`)" class="p-1 rounded-lg hover:bg-surface-3 text-text-2 hover:text-text-1">
          <X class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <!-- Command Input Bar -->
    <div class="flex items-center gap-2 px-3.5 py-2 border-b border-border-subtle bg-surface-0 shrink-0">
      <span class="font-mono text-xs font-bold text-accent select-none">git</span>
      <input
        bind:value={cmdInput}
        onkeydown={onKey}
        disabled={!repo || running}
        placeholder={repo ? 'status -sb, log --stat -n 5, gc --prune=now ... (↑/↓ for history)' : 'Open a repository first'}
        class="flex-1 bg-transparent font-mono text-xs text-text-1 placeholder:text-text-3 focus:outline-none"
      />
      <button
        type="button"
        onclick={() => runCmd()}
        disabled={!repo || running || !cmdInput.trim()}
        class="px-3 py-1 rounded-lg bg-accent text-on-accent font-semibold text-xs flex items-center gap-1 disabled:opacity-40"
      >
        {#if running}<Loader2 class="w-3 h-3 animate-spin" />{:else}<Play class="w-3 h-3" />{/if}
        Run
      </button>
    </div>

    <!-- Output Stream -->
    <div class="flex-1 overflow-y-auto p-3 font-mono text-[11px] space-y-2.5 bg-surface-0/70">
      {#each outputs as item (item.id)}
        <div class="rounded-xl border border-border-subtle bg-surface-1 p-2.5 space-y-1">
          <div class="flex items-center justify-between gap-2">
            <span class="font-semibold text-accent flex items-center gap-1.5">
              {#if item.exit_code === 0}
                <CheckCircle2 class="w-3.5 h-3.5 text-ok" />
              {:else}
                <XCircle class="w-3.5 h-3.5 text-err" />
              {/if}
              $ {item.command}
            </span>
            <span class="text-[10px] text-text-3 tabular-nums">exit {item.exit_code} · {item.duration_ms} ms</span>
          </div>
          {#if item.stdout}
            <pre class="whitespace-pre-wrap text-text-1 m-0 pt-1 max-h-40 overflow-auto">{item.stdout}</pre>
          {/if}
          {#if item.stderr}
            <pre class="whitespace-pre-wrap text-err m-0 pt-1">{item.stderr}</pre>
          {/if}
        </div>
      {:else}
        {#if liveLogs.length > 0}
          {#each liveLogs as lg}
            <div class="flex items-center justify-between text-text-2">
              <span>$ {lg.command} — {lg.summary}</span>
              <span class="text-text-3 tabular-nums">{lg.duration_ms} ms</span>
            </div>
          {/each}
        {:else}
          <div class="text-text-3">Ready. Run any Git command above or click a quick preset chip.</div>
        {/if}
      {/each}
    </div>
  </section>
{/if}
