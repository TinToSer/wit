<script lang="ts">
  import {
    Activity,
    Users,
    FileCode2,
    Flame,
    Clock,
    GitCommitHorizontal,
    RefreshCw,
    History,
    Loader2,
  } from 'lucide-svelte';
  import { api } from '../api';
  import type { RepoInsights } from '../types';

  interface Props {
    repo: string;
    refreshSeq: number;
    onOpenFileHistory: (path: string) => void;
    onToast: (msg: string, tone?: 'info' | 'ok' | 'err') => void;
  }

  let { repo, refreshSeq, onOpenFileHistory, onToast }: Props = $props();

  let insights = $state<RepoInsights | null>(null);
  let loading = $state(false);
  let hoveredDay = $state<{ date: string; count: number } | null>(null);

  const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const LANG_COLORS = [
    '#38bdf8', '#a78bfa', '#34d399', '#fbbf24', '#f472b6',
    '#2dd4bf', '#fb7185', '#60a5fa', '#c084fc', '#94a3b8',
  ];

  async function load() {
    if (!repo) return;
    loading = true;
    try {
      insights = await api.repoInsights(repo);
    } catch (e: unknown) {
      onToast(e instanceof Error ? e.message : String(e), 'err');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void repo;
    void refreshSeq;
    load();
  });

  // Build 52-week calendar matrix ending today
  let calendarCells = $derived.by(() => {
    const map = new Map<string, number>();
    let maxCount = 1;
    for (const d of insights?.heatmap ?? []) {
      map.set(d.date, d.count);
      if (d.count > maxCount) maxCount = d.count;
    }

    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const totalDays = 52 * 7;
    const start = new Date(today);
    start.setDate(today.getDate() - totalDays + 1);
    // Align to Sunday
    start.setDate(start.getDate() - start.getDay());

    const weeks: Array<Array<{ date: string; count: number; level: number }>> = [];
    const cursor = new Date(start);
    while (cursor <= today) {
      const week: Array<{ date: string; count: number; level: number }> = [];
      for (let d = 0; d < 7; d++) {
        const iso = `${cursor.getFullYear()}-${String(cursor.getMonth() + 1).padStart(2, '0')}-${String(cursor.getDate()).padStart(2, '0')}`;
        const count = map.get(iso) ?? 0;
        const level =
          count === 0 ? 0 : count >= maxCount * 0.75 ? 4 : count >= maxCount * 0.45 ? 3 : count >= maxCount * 0.2 ? 2 : 1;
        week.push({ date: iso, count, level });
        cursor.setDate(cursor.getDate() + 1);
      }
      weeks.push(week);
    }
    return weeks;
  });

  let peakHour = $derived.by(() => {
    const hrs = insights?.hour_counts ?? [];
    let best = 0;
    let bestVal = -1;
    hrs.forEach((v, idx) => {
      if (v > bestVal) {
        bestVal = v;
        best = idx;
      }
    });
    return `${String(best).padStart(2, '0')}:00`;
  });

  let maxWeekday = $derived(Math.max(1, ...(insights?.weekday_counts ?? [1])));
  let maxHour = $derived(Math.max(1, ...(insights?.hour_counts ?? [1])));
  let maxChurn = $derived(Math.max(1, ...(insights?.file_churn.map((f) => f.touches) ?? [1])));

  function initials(name: string) {
    return name
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((s) => s[0].toUpperCase())
      .join('');
  }
</script>

<div class="h-full overflow-y-auto bg-surface-0 p-6">
  <div class="max-w-6xl mx-auto space-y-6">
    <!-- Header -->
    <div class="flex items-center justify-between gap-3">
      <div>
        <h2 class="text-base font-bold text-text-1 flex items-center gap-2">
          <Activity class="w-5 h-5 text-accent" /> Repository Insights &amp; Pulse
        </h2>
        <p class="text-xs text-text-2 mt-0.5">
          Zero-bloat native SVG analytics computed directly from Git history — contribution heatmap, coding rhythm, language breakdown &amp; file-churn hotspots.
        </p>
      </div>
      <button
        onclick={load}
        disabled={loading}
        class="px-3 py-1.5 rounded-xl bg-surface-1 border border-border-strong text-xs text-text-1 hover:bg-surface-2 flex items-center gap-1.5 wit-card"
      >
        <RefreshCw class="w-3.5 h-3.5 {loading ? 'animate-spin text-accent' : ''}" /> Refresh
      </button>
    </div>

    {#if loading && !insights}
      <div class="flex items-center justify-center h-64 gap-2 text-xs text-text-2">
        <Loader2 class="w-4 h-4 animate-spin text-accent" /> Crunching repository telemetry...
      </div>
    {:else if insights}
      <!-- Top KPI Strip -->
      <div class="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-4">
          <div class="flex items-center justify-between text-xs text-text-2">
            <span>Commits Analyzed</span>
            <GitCommitHorizontal class="w-4 h-4 text-accent" />
          </div>
          <div class="text-2xl font-extrabold text-text-1 tabular-nums mt-1.5">
            {insights.total_commits.toLocaleString()}
          </div>
        </div>
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-4">
          <div class="flex items-center justify-between text-xs text-text-2">
            <span>Contributors</span>
            <Users class="w-4 h-4 text-accent-2" />
          </div>
          <div class="text-2xl font-extrabold text-text-1 tabular-nums mt-1.5">
            {insights.total_contributors.toLocaleString()}
          </div>
        </div>
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-4">
          <div class="flex items-center justify-between text-xs text-text-2">
            <span>Tracked Files</span>
            <FileCode2 class="w-4 h-4 text-ok" />
          </div>
          <div class="text-2xl font-extrabold text-text-1 tabular-nums mt-1.5">
            {insights.total_files.toLocaleString()}
          </div>
        </div>
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-4">
          <div class="flex items-center justify-between text-xs text-text-2">
            <span>Peak Commit Hour</span>
            <Clock class="w-4 h-4 text-warn" />
          </div>
          <div class="text-2xl font-extrabold text-text-1 font-mono tabular-nums mt-1.5">{peakHour}</div>
        </div>
      </div>

      <!-- 52-Week Contribution Activity Heatmap -->
      <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-5 space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1">52-Week Commit Activity Heatmap</h3>
          <div class="text-xs font-mono text-text-2 tabular-nums">
            {#if hoveredDay}
              <span class="text-accent font-semibold">{hoveredDay.count} commit(s)</span> on {hoveredDay.date}
            {:else}
              Hover any cell to inspect daily commit activity
            {/if}
          </div>
        </div>

        <div class="overflow-x-auto pb-1">
          <div class="inline-flex gap-[3px]">
            {#each calendarCells as week}
              <div class="flex flex-col gap-[3px]">
                {#each week as cell}
                  <button
                    type="button"
                    aria-label={`${cell.date}: ${cell.count} commits`}
                    onmouseenter={() => (hoveredDay = { date: cell.date, count: cell.count })}
                    onmouseleave={() => (hoveredDay = null)}
                    class="w-3 h-3 rounded-[3px] transition-transform hover:scale-125 {cell.level === 0
                      ? 'bg-surface-2'
                      : cell.level === 1
                        ? 'bg-emerald-500/30'
                        : cell.level === 2
                          ? 'bg-emerald-500/55'
                          : cell.level === 3
                            ? 'bg-emerald-500/80'
                            : 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.65)]'}"
                  ></button>
                {/each}
              </div>
            {/each}
          </div>
        </div>

        <div class="flex items-center justify-end gap-1.5 text-[10px] text-text-3">
          <span>Less</span>
          <span class="w-2.5 h-2.5 rounded-xs bg-surface-2"></span>
          <span class="w-2.5 h-2.5 rounded-xs bg-emerald-500/30"></span>
          <span class="w-2.5 h-2.5 rounded-xs bg-emerald-500/55"></span>
          <span class="w-2.5 h-2.5 rounded-xs bg-emerald-500/80"></span>
          <span class="w-2.5 h-2.5 rounded-xs bg-emerald-400"></span>
          <span>More</span>
        </div>
      </div>

      <!-- Language Composition -->
      {#if insights.languages.length > 0}
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-5 space-y-3">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1">Codebase Composition</h3>
          <div class="h-3 rounded-full overflow-hidden flex bg-surface-2">
            {#each insights.languages as lang, i}
              <div
                style="width: {lang.percent}%; background: {LANG_COLORS[i % LANG_COLORS.length]};"
                title="{lang.language}: {lang.files} files ({lang.percent}%)"
              ></div>
            {/each}
          </div>
          <div class="flex flex-wrap gap-3 text-xs">
            {#each insights.languages as lang, i}
              <div class="flex items-center gap-1.5">
                <span class="w-2.5 h-2.5 rounded-full" style="background: {LANG_COLORS[i % LANG_COLORS.length]};"></span>
                <span class="font-medium text-text-1">{lang.language}</span>
                <span class="text-text-3 font-mono tabular-nums">{lang.percent}% ({lang.files})</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      <!-- Two-column Rhythm & Contributors -->
      <div class="grid grid-cols-1 lg:grid-cols-2 gap-5">
        <!-- Coding Rhythm (Weekday + 24h) -->
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-5 space-y-5">
          <div class="space-y-3">
            <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1">Commits by Weekday</h3>
            <div class="grid grid-cols-7 gap-2 items-end h-28 pt-2">
              {#each insights.weekday_counts as cnt, idx}
                <div class="flex flex-col items-center gap-1 h-full justify-end">
                  <span class="text-[10px] font-mono text-text-3 tabular-nums">{cnt}</span>
                  <div class="w-full rounded-t-md bg-surface-2 flex-1 flex items-end overflow-hidden max-h-20">
                    <div
                      class="w-full rounded-t-md bg-gradient-to-t from-accent to-accent-2 transition-all duration-300"
                      style="height: {Math.max(6, (cnt / maxWeekday) * 100)}%"
                    ></div>
                  </div>
                  <span class="text-[10px] text-text-2">{WEEKDAYS[idx]}</span>
                </div>
              {/each}
            </div>
          </div>

          <div class="space-y-2.5 pt-3 border-t border-border-subtle">
            <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1">24-Hour Coding Pulse</h3>
            <div class="grid grid-cols-24 gap-0.5 items-end h-16">
              {#each insights.hour_counts as cnt, hr}
                <div
                  title="{String(hr).padStart(2, '0')}:00 — {cnt} commit(s)"
                  class="rounded-t-xs bg-accent/75 hover:bg-accent transition-all"
                  style="height: {Math.max(6, (cnt / maxHour) * 100)}%"
                ></div>
              {/each}
            </div>
            <div class="flex justify-between text-[10px] font-mono text-text-3">
              <span>00:00</span><span>06:00</span><span>12:00</span><span>18:00</span><span>23:00</span>
            </div>
          </div>
        </div>

        <!-- Top Contributors -->
        <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-5 space-y-3">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1">Top Contributors</h3>
          <div class="space-y-2.5 max-h-72 overflow-y-auto pr-1">
            {#each insights.contributors as c, idx}
              {@const share = Math.round((c.commits / Math.max(1, insights.total_commits)) * 100)}
              <div class="flex items-center gap-3 p-2 rounded-xl bg-surface-0 border border-border-subtle">
                <div
                  class="w-8 h-8 rounded-full flex items-center justify-center text-xs font-bold text-white shrink-0"
                  style="background: {LANG_COLORS[idx % LANG_COLORS.length]};"
                >
                  {initials(c.name)}
                </div>
                <div class="flex-1 min-w-0">
                  <div class="flex items-center justify-between gap-2 text-xs">
                    <span class="font-semibold text-text-1 truncate">{c.name}</span>
                    <span class="font-mono tabular-nums text-accent shrink-0">{c.commits} ({share}%)</span>
                  </div>
                  <div class="h-1.5 rounded-full bg-surface-2 overflow-hidden mt-1">
                    <div class="h-full rounded-full bg-accent" style="width: {Math.max(4, share)}%"></div>
                  </div>
                </div>
              </div>
            {/each}
          </div>
        </div>
      </div>

      <!-- File Churn Hotspots -->
      <div class="rounded-2xl bg-surface-1 border border-border-subtle wit-card p-5 space-y-3">
        <div class="flex items-center justify-between">
          <h3 class="text-xs font-semibold uppercase tracking-wider text-text-1 flex items-center gap-1.5">
            <Flame class="w-4 h-4 text-warn" /> File Churn Hotspots (Most Frequently Changed)
          </h3>
          <span class="text-[11px] text-text-3">Click any file to open its Time-Travel History</span>
        </div>
        <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          {#each insights.file_churn as fc}
            <button
              type="button"
              onclick={() => onOpenFileHistory(fc.path)}
              class="text-left p-2.5 rounded-xl bg-surface-0 border border-border-subtle hover:border-accent/40 transition-all space-y-1.5 group"
            >
              <div class="flex items-center justify-between gap-2 text-xs">
                <span class="font-mono text-text-1 truncate group-hover:text-accent">{fc.path}</span>
                <span class="font-mono tabular-nums text-[11px] text-warn shrink-0 flex items-center gap-1">
                  {fc.touches}× <History class="w-3 h-3 opacity-60" />
                </span>
              </div>
              <div class="h-1 rounded-full bg-surface-2 overflow-hidden">
                <div class="h-full rounded-full bg-amber-500/80" style="width: {(fc.touches / maxChurn) * 100}%"></div>
              </div>
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>
