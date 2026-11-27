<script lang="ts">
  import {
    Zap,
    Bot,
    Plus,
    Play,
    FlaskConical,
    Trash2,
    Terminal,
    Mail,
    Webhook,
    Bell,
    GitBranch,
    Sparkles,
    CheckCircle2,
    XCircle,
    Clock,
    Sliders,
    FolderSearch,
  } from 'lucide-svelte';
  import { api } from '../api';
  import FileBrowserModal from './FileBrowserModal.svelte';
  import type {
    AiAnnotation,
    AiProvider,
    AutomationConfig,
    DryRunResult,
    RuleRunRecord,
    TriggerKind,
    WorkflowAction,
    WorkflowRule,
  } from '../types';

  interface Props {
    repo: string;
    config: AutomationConfig;
    runs: RuleRunRecord[];
    annotations: AiAnnotation[];
    onConfigChanged: (cfg: AutomationConfig) => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { repo, config, runs, annotations, onConfigChanged, onToast }: Props = $props();

  let subTab = $state<'rules' | 'runs' | 'ai'>('rules');
  let rules = $state<WorkflowRule[]>([]);
  let presets = $state<WorkflowRule[]>([]);
  let placeholders = $state<Array<{ token: string; description: string }>>([]);
  let editing = $state<WorkflowRule | null>(null);
  let dryRunResult = $state<DryRunResult | null>(null);
  let testSha = $state('');

  // Local editable comma-separated strings when editing a rule
  let branchGlobsStr = $state('');
  let fileGlobsStr = $state('');

  // Reusable file/folder picker state for Scope, Program executable, Working Dir & CLI Agent
  let picker = $state<{
    open: boolean;
    mode: 'dir' | 'file';
    title: string;
    initialPath: string;
    onPick: (p: string) => void;
  }>({
    open: false,
    mode: 'dir',
    title: 'Browse',
    initialPath: '',
    onPick: () => {},
  });

  function openPicker(mode: 'dir' | 'file', title: string, initialPath: string, onPick: (p: string) => void) {
    picker = { open: true, mode, title, initialPath, onPick };
  }

  async function loadAll() {
    try {
      const [r, p, ph] = await Promise.all([api.rules(), api.presets(), api.placeholders()]);
      rules = r;
      presets = p;
      placeholders = ph;
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  $effect(() => {
    loadAll();
  });

  function startNewRule(template?: WorkflowRule) {
    const base: WorkflowRule = template
      ? structuredClone(template)
      : {
          id: '',
          name: 'New Automation Rule',
          description: '',
          enabled: true,
          repo_path: null,
          trigger: 'remote_fetch',
          conditions: {
            branch_globs: ['main'],
            file_globs: [],
            commit_message_regex: null,
            author_regex: null,
            diff_pattern_regex: null,
            schedule_interval_secs: 300,
          },
          actions: [
            {
              type: 'run_program',
              command: 'python',
              args: ['-c', 'print("Matched", "{{branch}}", "{{commit.short_sha}}")'],
              timeout_secs: 60,
            },
          ],
          shortcut: null,
          created_at: 0,
          updated_at: 0,
        };
    editing = base;
    branchGlobsStr = base.conditions.branch_globs.join(', ');
    fileGlobsStr = base.conditions.file_globs.join(', ');
    dryRunResult = null;
  }

  function addAction(kind: WorkflowAction['type']) {
    if (!editing) return;
    const action: WorkflowAction =
      kind === 'run_program'
        ? { type: 'run_program', command: 'echo', args: ['{{branch}}', '{{commit.short_sha}}'], timeout_secs: 60 }
        : kind === 'ai_agent'
          ? {
              type: 'ai_agent',
              name: 'AI Reviewer',
              provider: 'ollama',
              model: 'llama3.2',
              endpoint: 'http://127.0.0.1:11434',
              prompt_template: 'Review commit {{commit.short_sha}} ({{commit.subject}}) on {{branch}} for bugs and security risks.',
              save_as_annotation: true,
              include_diff: true,
              max_diff_chars: 16000,
            }
          : kind === 'send_email'
            ? {
                type: 'send_email',
                smtp_host: 'smtp.example.com',
                smtp_port: 587,
                username: '',
                password_env: 'WIT_SMTP_PASSWORD',
                from: 'wit@example.com',
                to: ['dev@example.com'],
                subject_template: '[wit] {{repo.name}} {{branch}} {{commit.short_sha}}',
                body_template: 'Commit: {{commit.subject}}\nAuthor: {{commit.author}}\nFiles:\n{{files.changed_lines}}',
              }
            : kind === 'webhook'
              ? {
                  type: 'webhook',
                  url: 'https://hooks.example.com/notify',
                  method: 'POST',
                  body_template: '{"repo":"{{repo.name}}","branch":"{{branch}}","sha":"{{commit.sha}}","subject":"{{commit.subject}}"}',
                }
              : kind === 'git_action'
                ? { type: 'git_action', args: ['status', '--short'] }
                : {
                    type: 'notify',
                    title_template: 'Rule {{rule.name}} triggered',
                    body_template: '{{branch}} @ {{commit.short_sha}}: {{commit.subject}}',
                    severity: 'info',
                  };
    editing.actions = [...editing.actions, action];
  }

  async function saveEditing() {
    if (!editing) return;
    editing.conditions.branch_globs = branchGlobsStr
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    editing.conditions.file_globs = fileGlobsStr
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      await api.saveRule(editing);
      onToast(`Saved workflow "${editing.name}"`, 'ok');
      editing = null;
      await loadAll();
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function runOrTest(ruleId: string, dryRun: boolean, force = false) {
    if (!repo) {
      onToast('Open a repository first to test/run rules', 'err');
      return;
    }
    try {
      const res = await api.runRule(ruleId, repo, testSha.trim() || undefined, dryRun, force);
      dryRunResult = res;
      if (dryRun) {
        onToast(res.condition_report.matched ? 'Dry-run: Conditions MATCHED!' : 'Dry-run: Conditions did not match', 'info');
      } else {
        onToast(`Executed "${res.rule_name}"`, 'ok');
      }
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }

  async function saveCfg(patch: Partial<AutomationConfig>) {
    const next = { ...config, ...patch };
    try {
      const saved = await api.saveAutomationConfig(next);
      onConfigChanged(saved);
      onToast(`Automation Mode ${saved.enabled ? 'ENABLED' : 'paused'}`, saved.enabled ? 'ok' : 'info');
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    }
  }
</script>

<div class="h-full overflow-y-auto bg-surface-0 p-6">
  <div class="max-w-6xl mx-auto space-y-6">
    <!-- Master Automation Mode Banner -->
    <div class="rounded-2xl border p-5 flex flex-wrap items-center justify-between gap-4 wit-card transition-all {config.enabled
      ? 'bg-emerald-500/10 border-emerald-500/35 shadow-lg shadow-emerald-500/10'
      : 'bg-surface-1 border-border-strong'}">
      <div class="flex items-center gap-3.5">
        <div class="w-11 h-11 rounded-2xl flex items-center justify-center {config.enabled
          ? 'bg-emerald-500/20 text-ok'
          : 'bg-surface-2 text-text-3'}">
          <Zap class="w-5 h-5" />
        </div>
        <div>
          <div class="flex items-center gap-2">
            <h2 class="text-sm font-bold text-text-1">Automation & AI Workflow Engine</h2>
            <span class="px-2 py-0.5 rounded-full text-[10px] font-bold uppercase {config.enabled
              ? 'bg-emerald-500/20 text-ok'
              : 'bg-surface-2 text-text-3'}">
              {config.enabled ? 'Live Daemon Active' : 'Standby'}
            </span>
          </div>
          <p class="text-xs text-text-2 mt-0.5">
            Auto-fetches remote branches, detects diff patterns/file changes, triggers external programs with safe <code class="font-mono text-accent">&#123;&#123;placeholders&#125;&#125;</code>, emails, webhooks, and AI review agents.
          </p>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-4">
        <div class="flex items-center gap-2 text-xs text-text-2">
          <Sliders class="w-3.5 h-3.5" />
          <span>Auto-fetch every</span>
          <input
            type="number"
            min="10"
            value={config.fetch_interval_secs}
            onchange={(e) => saveCfg({ fetch_interval_secs: Number((e.target as HTMLInputElement).value) || 60 })}
            class="w-16 px-2 py-1 rounded-lg bg-surface-0 border border-border-strong font-mono tabular-nums text-xs text-text-1 text-center"
          />
          <span>sec</span>
        </div>

        <!-- Master Toggle Switch -->
        <button
          onclick={() => saveCfg({ enabled: !config.enabled })}
          class="flex items-center gap-2.5 px-4 py-2 rounded-xl font-semibold text-xs transition-all {config.enabled
            ? 'bg-emerald-600 dark:bg-emerald-500 text-white dark:text-slate-950 shadow-lg shadow-emerald-500/25'
            : 'bg-surface-2 text-text-1 border border-border-strong hover:bg-surface-3'}"
        >
          <span class="w-2 h-2 rounded-full {config.enabled ? 'bg-white dark:bg-slate-950 wit-pulse-dot' : 'bg-text-3'}"></span>
          <span>{config.enabled ? 'Automation Mode: ON' : 'Enable Automation Mode'}</span>
        </button>
      </div>
    </div>

    <!-- Sub-tabs -->
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-1.5">
        {#each [
          { id: 'rules' as const, label: `Workflows & Macros (${rules.length})`, Icon: Zap },
          { id: 'runs' as const, label: `Execution Logs (${runs.length})`, Icon: Clock },
          { id: 'ai' as const, label: `AI Reviews Inbox (${annotations.length})`, Icon: Bot },
        ] as t}
          <button
            onclick={() => (subTab = t.id)}
            class="px-3.5 py-2 rounded-xl text-xs font-medium flex items-center gap-1.5 transition-colors {subTab === t.id
              ? 'bg-accent/15 text-accent border border-accent/30'
              : 'bg-surface-1 text-text-2 border border-border-subtle hover:text-text-1'}"
          >
            <t.Icon class="w-3.5 h-3.5" /> {t.label}
          </button>
        {/each}
      </div>

      <div class="flex items-center gap-2">
        <input
          bind:value={testSha}
          placeholder="Optional commit SHA for dry-run (default HEAD)"
          class="w-60 px-3 py-1.5 rounded-xl bg-surface-1 border border-border-strong text-xs font-mono text-text-1"
        />
        <button
          onclick={() => startNewRule()}
          class="px-4 py-2 rounded-xl bg-accent text-on-accent font-semibold text-xs flex items-center gap-1.5 hover:brightness-110 shadow-sm shadow-accent/20"
        >
          <Plus class="w-3.5 h-3.5" /> New Workflow Rule
        </button>
      </div>
    </div>

    <!-- Rule Builder Drawer -->
    {#if editing}
      <div class="rounded-2xl border border-accent/40 bg-surface-1 wit-card p-5 space-y-5 shadow-2xl">
        <div class="flex items-center justify-between border-b border-border-subtle pb-3">
          <h3 class="text-sm font-semibold text-text-1">{editing.id ? 'Edit Workflow Rule' : 'Create Workflow Rule'}</h3>
          <div class="flex gap-2">
            <button onclick={() => (editing = null)} class="px-3 py-1.5 rounded-lg text-xs text-text-2 hover:bg-surface-2">Cancel</button>
            <button onclick={saveEditing} class="px-4 py-1.5 rounded-lg bg-accent text-on-accent font-semibold text-xs">Save Workflow</button>
          </div>
        </div>

        <div class="grid grid-cols-1 md:grid-cols-3 gap-3">
          <div>
            <label for="rule-name" class="block text-[11px] text-text-2 mb-1">Rule Name</label>
            <input id="rule-name" bind:value={editing.name} class="w-full px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs" />
          </div>
          <div>
            <label for="rule-trigger" class="block text-[11px] text-text-2 mb-1">Trigger Event</label>
            <select id="rule-trigger" bind:value={editing.trigger} class="w-full px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs">
              <option value="remote_fetch">Remote Auto-Fetch (New Commits)</option>
              <option value="local_commit">Local Commit</option>
              <option value="branch_change">Branch Switch / Checkout</option>
              <option value="file_change">Working Tree File Change</option>
              <option value="schedule">Periodic Schedule Timer</option>
              <option value="manual_macro">Manual 1-Click Macro</option>
            </select>
          </div>
          <div>
            <label for="rule-scope" class="block text-[11px] text-text-2 mb-1">Scope (blank = all watched repos)</label>
            <div class="flex items-center gap-1.5">
              <input id="rule-scope" bind:value={editing.repo_path} placeholder={repo || 'All repositories'} class="flex-1 min-w-0 px-3 py-2 rounded-xl bg-surface-0 border border-border-strong text-xs font-mono" />
              <button
                type="button"
                onclick={() => openPicker('dir', 'Select Target Repository Folder', editing?.repo_path || repo, (p) => { if (editing) editing.repo_path = p; })}
                title="Browse repository folder"
                class="px-2.5 py-2 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs text-text-1 shrink-0"
              >
                <FolderSearch class="w-3.5 h-3.5 text-accent" />
              </button>
            </div>
          </div>
        </div>

        <!-- Conditions -->
        <div class="rounded-xl bg-surface-0 border border-border-subtle p-4 space-y-3">
          <div class="text-xs font-semibold text-text-1">Conditions (When to Fire)</div>
          <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <label for="cond-br" class="block text-[11px] text-text-2 mb-1">Branch Globs (comma-separated)</label>
              <input id="cond-br" bind:value={branchGlobsStr} placeholder="main, release/*, feature/*" class="w-full px-3 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
            </div>
            <div>
              <label for="cond-files" class="block text-[11px] text-text-2 mb-1">Changed File Globs (comma-separated)</label>
              <input id="cond-files" bind:value={fileGlobsStr} placeholder="src/**/*.rs, *.sql, package.json" class="w-full px-3 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
            </div>
            <div>
              <label for="cond-diff" class="block text-[11px] text-text-2 mb-1">Diff Content Regex (matches added/removed lines!)</label>
              <input id="cond-diff" bind:value={editing.conditions.diff_pattern_regex} placeholder="(?i)(TODO|SECRET|DROP TABLE|unsafe)" class="w-full px-3 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
            </div>
            <div>
              <label for="cond-msg" class="block text-[11px] text-text-2 mb-1">Commit Message Regex (optional)</label>
              <input id="cond-msg" bind:value={editing.conditions.commit_message_regex} placeholder="^feat|^fix|BREAKING" class="w-full px-3 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
            </div>
          </div>
        </div>

        <!-- Available Placeholder Chips -->
        <div class="space-y-1.5">
          <div class="text-[11px] text-text-2">Click any placeholder token to copy for arguments, prompts, or emails:</div>
          <div class="flex flex-wrap gap-1.5">
            {#each placeholders as ph}
              <button
                type="button"
                onclick={() => {
                  navigator.clipboard.writeText(ph.token);
                  onToast(`Copied ${ph.token}`, 'info');
                }}
                title={ph.description}
                class="px-2 py-0.5 rounded-md bg-accent/10 text-accent hover:bg-accent/20 font-mono text-[10px] transition-colors"
              >
                {ph.token}
              </button>
            {/each}
          </div>
        </div>

        <!-- Actions List -->
        <div class="space-y-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="text-xs font-semibold text-text-1">Actions Pipeline ({editing.actions.length})</span>
            <div class="flex flex-wrap gap-1.5">
              {#each [
                { kind: 'run_program' as WorkflowAction['type'], label: 'External Program', Icon: Terminal },
                { kind: 'ai_agent' as WorkflowAction['type'], label: 'AI Agent', Icon: Bot },
                { kind: 'send_email' as WorkflowAction['type'], label: 'Email (SMTP)', Icon: Mail },
                { kind: 'webhook' as WorkflowAction['type'], label: 'Webhook', Icon: Webhook },
                { kind: 'notify' as WorkflowAction['type'], label: 'Notify', Icon: Bell },
                { kind: 'git_action' as WorkflowAction['type'], label: 'Git Cmd', Icon: GitBranch },
              ] as ab}
                <button
                  type="button"
                  onclick={() => addAction(ab.kind)}
                  class="px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-[11px] text-text-1 flex items-center gap-1"
                >
                  <ab.Icon class="w-3 h-3 text-accent" /> + {ab.label}
                </button>
              {/each}
            </div>
          </div>

          {#each editing.actions as act, idx}
            <div class="rounded-xl border border-border-strong bg-surface-0 p-3.5 space-y-2.5">
              <div class="flex items-center justify-between">
                <span class="text-xs font-semibold uppercase tracking-wider text-accent">#{idx + 1} · {act.type.replace('_', ' ')}</span>
                <button
                  type="button"
                  onclick={() => (editing!.actions = editing!.actions.filter((_, i) => i !== idx))}
                  class="text-red-400 hover:bg-red-500/15 p-1 rounded"
                >
                  <Trash2 class="w-3.5 h-3.5" />
                </button>
              </div>

              {#if act.type === 'run_program'}
                <div class="grid grid-cols-1 md:grid-cols-3 gap-2">
                  <div class="flex items-center gap-1">
                    <input bind:value={act.command} placeholder="Program (e.g. python, powershell, node)" class="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                    <button
                      type="button"
                      onclick={() => openPicker('file', 'Select Program or Script', act.command || repo, (p) => { act.command = p; })}
                      title="Browse executable or script"
                      class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong shrink-0"
                    >
                      <FolderSearch class="w-3.5 h-3.5 text-accent" />
                    </button>
                  </div>
                  <input
                    value={act.args.join(' | ')}
                    onchange={(e) => (act.args = (e.target as HTMLInputElement).value.split('|').map((s) => s.trim()).filter(Boolean))}
                    placeholder={'Args separated by | (e.g. script.py | {{branch}} | {{commit.sha}})'}
                    class="md:col-span-2 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono"
                  />
                </div>
                <div class="flex items-center gap-1.5">
                  <input bind:value={act.cwd} placeholder="Working directory (optional, defaults to repo root)" class="flex-1 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  <button
                    type="button"
                    onclick={() => openPicker('dir', 'Select Working Directory', act.cwd || repo, (p) => { act.cwd = p; })}
                    title="Browse working directory"
                    class="px-2.5 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong text-xs text-text-1 flex items-center gap-1 shrink-0"
                  >
                    <FolderSearch class="w-3.5 h-3.5 text-accent" /> Browse
                  </button>
                </div>
              {:else if act.type === 'ai_agent'}
                <div class="grid grid-cols-3 gap-2">
                  <input bind:value={act.name} placeholder="Agent display name" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs" />
                  <select bind:value={act.provider} class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs">
                    <option value="ollama">Local Ollama</option>
                    <option value="open_ai_compatible">OpenAI-Compatible API</option>
                    <option value="gemini">Google Gemini API</option>
                    <option value="anthropic">Anthropic Claude API</option>
                    <option value="cli_agent">Local CLI Agent</option>
                  </select>
                  {#if act.provider === 'cli_agent'}
                    <div class="flex items-center gap-1">
                      <input bind:value={act.cli_command} placeholder="CLI binary (claude, gemini, codex)" class="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                      <button
                        type="button"
                        onclick={() => openPicker('file', 'Select CLI AI Agent Binary', act.cli_command || '', (p) => { act.cli_command = p; })}
                        title="Browse CLI binary"
                        class="p-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border-strong shrink-0"
                      >
                        <FolderSearch class="w-3.5 h-3.5 text-accent" />
                      </button>
                    </div>
                  {:else}
                    <input bind:value={act.model} placeholder="Model name" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  {/if}
                </div>
                <div class="grid grid-cols-2 gap-2">
                  <input bind:value={act.endpoint} placeholder="Custom API endpoint (optional)" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  <input bind:value={act.api_key_env} placeholder="API key ENV var (e.g. GEMINI_API_KEY)" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                </div>
                <textarea bind:value={act.prompt_template} rows="3" placeholder={'AI Prompt template with {{placeholders}}...'} class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs"></textarea>
              {:else if act.type === 'send_email'}
                <div class="grid grid-cols-3 gap-2">
                  <input bind:value={act.smtp_host} placeholder="SMTP host" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  <input bind:value={act.from} placeholder="From email" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  <input
                    value={act.to.join(', ')}
                    onchange={(e) => (act.to = (e.target as HTMLInputElement).value.split(',').map((s) => s.trim()).filter(Boolean))}
                    placeholder="To emails (comma-separated)"
                    class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono"
                  />
                </div>
                <input bind:value={act.subject_template} placeholder="Subject template" class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs" />
                <textarea bind:value={act.body_template} rows="2" placeholder="Email body template" class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs"></textarea>
              {:else if act.type === 'webhook'}
                <div class="grid grid-cols-4 gap-2">
                  <input bind:value={act.method} class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                  <input bind:value={act.url} placeholder="Webhook URL" class="col-span-3 px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono" />
                </div>
                <textarea bind:value={act.body_template} rows="2" class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono"></textarea>
              {:else if act.type === 'notify'}
                <div class="grid grid-cols-2 gap-2">
                  <input bind:value={act.title_template} placeholder="Notification title" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs" />
                  <input bind:value={act.body_template} placeholder="Notification body" class="px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs" />
                </div>
              {:else if act.type === 'git_action'}
                <input
                  value={act.args.join(' ')}
                  onchange={(e) => (act.args = (e.target as HTMLInputElement).value.split(/\s+/).filter(Boolean))}
                  placeholder={'Git subcommand args (e.g. tag -a build-{{commit.short_sha}} -m auto)'}
                  class="w-full px-2.5 py-1.5 rounded-lg bg-surface-1 border border-border-strong text-xs font-mono"
                />
              {/if}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Dry-Run Result Panel -->
    {#if dryRunResult}
      <div class="rounded-2xl border p-4 space-y-3 {dryRunResult.condition_report.matched
        ? 'bg-emerald-500/8 border-emerald-500/30'
        : 'bg-amber-500/8 border-amber-500/30'}">
        <div class="flex items-center justify-between">
          <div class="text-xs font-semibold text-text-1">
            Simulation Report: {dryRunResult.rule_name} — {dryRunResult.condition_report.matched ? 'MATCHED' : 'NOT MATCHED'}
          </div>
          <button onclick={() => (dryRunResult = null)} class="text-xs text-text-2 hover:text-text-1">Dismiss</button>
        </div>
        <div class="flex flex-wrap gap-2">
          {#each dryRunResult.condition_report.reasons as r}
            <span class="px-2 py-0.5 rounded bg-surface-1 text-[11px] text-text-2">{r}</span>
          {/each}
        </div>
        <div class="space-y-1.5">
          {#each dryRunResult.planned_actions as pa}
            <div class="px-3 py-2 rounded-xl bg-surface-1 border border-border-subtle font-mono text-[11px]">
              <span class="text-accent uppercase mr-2">[{pa.action_type}]</span>
              <span class="text-text-1">{pa.command_preview}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#if subTab === 'rules'}
      <!-- Saved Rules -->
      <div class="space-y-3">
        {#each rules as rule}
          <div class="rounded-2xl border border-border-subtle bg-surface-1 p-4 flex flex-wrap items-center justify-between gap-4 hover:border-border-strong transition-colors">
            <div class="space-y-1 min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="px-2 py-0.5 rounded-md bg-accent/15 text-accent font-mono text-[10px] font-semibold uppercase">
                  {rule.trigger.replace('_', ' ')}
                </span>
                <h3 class="text-xs font-semibold text-text-1">{rule.name}</h3>
                <span class="text-[11px] text-text-3">{rule.actions.length} action(s)</span>
              </div>
              {#if rule.description}
                <p class="text-xs text-text-2">{rule.description}</p>
              {/if}
              <div class="flex flex-wrap gap-1.5 pt-1">
                {#each rule.conditions.branch_globs as bg}
                  <span class="px-1.5 py-0.5 rounded bg-surface-2 font-mono text-[10px] text-ok">branch:{bg}</span>
                {/each}
                {#each rule.conditions.file_globs as fg}
                  <span class="px-1.5 py-0.5 rounded bg-surface-2 font-mono text-[10px] text-accent">file:{fg}</span>
                {/each}
                {#if rule.conditions.diff_pattern_regex}
                  <span class="px-1.5 py-0.5 rounded bg-surface-2 font-mono text-[10px] text-warn">diff:/{rule.conditions.diff_pattern_regex}/</span>
                {/if}
              </div>
            </div>

            <div class="flex items-center gap-1.5 shrink-0">
              <button
                onclick={() => runOrTest(rule.id, true)}
                class="px-2.5 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-1 flex items-center gap-1"
                title="Dry-run test against HEAD or specified SHA"
              >
                <FlaskConical class="w-3.5 h-3.5 text-warn" /> Dry-Run
              </button>
              <button
                onclick={() => runOrTest(rule.id, false, true)}
                class="px-2.5 py-1.5 rounded-lg bg-emerald-500/15 text-ok hover:bg-emerald-500/25 text-xs font-medium flex items-center gap-1"
                title="Execute rule now"
              >
                <Play class="w-3.5 h-3.5" /> Run Now
              </button>
              <button
                onclick={() => startNewRule(rule)}
                class="px-2.5 py-1.5 rounded-lg bg-surface-2 hover:bg-surface-3 text-xs text-text-2 hover:text-text-1"
              >
                Edit
              </button>
              <button
                onclick={async () => {
                  await api.deleteRule(rule.id);
                  onToast(`Deleted "${rule.name}"`, 'info');
                  loadAll();
                }}
                class="p-1.5 rounded-lg text-err hover:bg-red-500/15"
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        {:else}
          <div class="rounded-2xl border border-dashed border-border-strong p-8 text-center text-xs text-text-2">
            No custom workflows yet. Pick a 1-click blueprint below or create your own!
          </div>
        {/each}
      </div>

      <!-- Ready-to-Use Blueprints -->
      <div class="space-y-3 pt-2">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-text-2 flex items-center gap-1.5">
          <Sparkles class="w-3.5 h-3.5 text-accent-2" /> Starter Blueprints
        </h3>
        <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
          {#each presets as preset}
            <div class="rounded-2xl border border-border-subtle bg-surface-1 p-4 flex flex-col justify-between gap-3">
              <div>
                <div class="text-xs font-semibold text-text-1">{preset.name}</div>
                <p class="text-[11px] text-text-2 mt-1 leading-relaxed">{preset.description}</p>
              </div>
              <button
                onclick={() => startNewRule(preset)}
                class="self-start px-3 py-1.5 rounded-lg bg-accent-2/15 text-accent-2 hover:bg-accent-2/25 text-xs font-medium"
              >
                Use Blueprint →
              </button>
            </div>
          {/each}
        </div>
      </div>

    {:else if subTab === 'runs'}
      <div class="space-y-3">
        {#each runs as run}
          <details class="rounded-2xl border border-border-subtle bg-surface-1 p-4">
            <summary class="cursor-pointer flex items-center justify-between gap-3 text-xs">
              <div class="flex items-center gap-2.5">
                {#if run.status === 'success'}
                  <CheckCircle2 class="w-4 h-4 text-ok" />
                {:else if run.status === 'failed'}
                  <XCircle class="w-4 h-4 text-err" />
                {:else}
                  <Clock class="w-4 h-4 text-accent" />
                {/if}
                <span class="font-semibold text-text-1">{run.rule_name}</span>
                <span class="font-mono text-[11px] text-text-3">{run.branch} · {run.commit_sha?.slice(0, 7) ?? 'worktree'}</span>
              </div>
              <div class="flex items-center gap-3 text-[11px] text-text-3 font-mono tabular-nums">
                <span>{run.duration_ms} ms</span>
                <span>{new Date(run.started_at * 1000).toLocaleTimeString()}</span>
              </div>
            </summary>
            <div class="mt-3 space-y-2 pt-3 border-t border-border-subtle">
              {#each run.logs as l}
                <div class="rounded-xl bg-surface-0 border border-border-subtle p-3 font-mono text-[11px] space-y-1">
                  <div class="flex justify-between">
                    <span class="text-accent">[{l.action_type}] {l.command_preview}</span>
                    <span class={l.status === 'success' ? 'text-ok' : 'text-err'}>{l.status} ({l.duration_ms}ms)</span>
                  </div>
                  {#if l.stdout}<pre class="text-text-1 whitespace-pre-wrap m-0 pt-1">{l.stdout}</pre>{/if}
                  {#if l.stderr}<pre class="text-err whitespace-pre-wrap m-0 pt-1">{l.stderr}</pre>{/if}
                </div>
              {/each}
            </div>
          </details>
        {:else}
          <div class="p-10 text-center text-xs text-text-3">No workflow runs recorded yet.</div>
        {/each}
      </div>

    {:else if subTab === 'ai'}
      <div class="space-y-3">
        {#each annotations as ann}
          <div class="rounded-2xl border border-accent-2/25 bg-surface-1 p-4 space-y-2">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2 text-xs">
                <Bot class="w-4 h-4 text-accent-2" />
                <span class="font-semibold text-text-1">{ann.agent_name}</span>
                <span class="font-mono text-accent">{ann.commit_sha.slice(0, 7)}</span>
                <span class="px-2 py-0.5 rounded-full text-[10px] font-bold uppercase bg-accent-2/15 text-accent-2">{ann.severity}</span>
              </div>
              <button
                onclick={async () => {
                  await api.deleteAnnotation(ann.id);
                  onToast('Deleted annotation', 'info');
                }}
                class="p-1 rounded text-text-3 hover:text-red-400"
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
            <pre class="whitespace-pre-wrap font-sans text-xs text-text-1 leading-relaxed bg-surface-0 p-3 rounded-xl border border-border-subtle">{ann.content_markdown}</pre>
          </div>
        {:else}
          <div class="p-10 text-center text-xs text-text-3">No AI review annotations yet. Trigger an AI Review from any commit or via an Automation rule!</div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<FileBrowserModal
  open={picker.open}
  mode={picker.mode}
  title={picker.title}
  initialPath={picker.initialPath}
  onClose={() => (picker.open = false)}
  onSelect={(p) => picker.onPick(p)}
/>
