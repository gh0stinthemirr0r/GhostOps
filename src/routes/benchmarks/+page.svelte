<script lang="ts">
  import { modal } from '$lib/utils/modal';
  import BenchmarkCard from '$components/BenchmarkCard.svelte';
  import BenchmarkHistoryChart from '$components/BenchmarkHistoryChart.svelte';
  import ProgressBar from '$components/ProgressBar.svelte';
  import { snapshot } from '$stores/telemetry';
  import {
    benchmarkResults, activeBenchmark, benchmarkProgress, benchmarkError,
    latestByTest, bestByTest, loadBenchmarkHistory, executeBenchmark
  } from '$stores/benchmarks';
  import { getBenchmarkBaselines, createBenchmarkBaseline, activateBaseline, deleteBaseline, getReferenceScores } from '$api/tauri';
  import { normalizeBenchmarkTestType } from '$lib/utils/format';
  import type { BenchmarkResult } from '$types/ghost';
  import type { BenchmarkBaseline, ReferenceScore, BenchmarkScoreSet } from '$types/ghost';

  // ── Card Definitions ─────────────────────────────────────────────
  interface BenchCard {
    testType: string;
    title: string;
    icon: string;
    description: string;
    defaultDuration: number;
  }

  const cards: BenchCard[] = [
    {
      testType: 'cpu_integer',
      title: 'CPU Integer',
      icon: '\u26A1',
      description: 'N-Queens solver \u2014 tests integer ALU throughput',
      defaultDuration: 10,
    },
    {
      testType: 'cpu_float',
      title: 'CPU Float',
      icon: '\uD83E\uDDEE',
      description: 'Matrix multiply \u2014 tests FP64 throughput',
      defaultDuration: 10,
    },
    {
      testType: 'memory',
      title: 'Memory BW',
      icon: '\uD83E\uDDE0',
      description: 'Sequential read/write/copy \u2014 measures RAM bandwidth',
      defaultDuration: 10,
    },
    {
      testType: 'stability',
      title: 'Stability',
      icon: '\uD83D\uDD25',
      description: '60-second CPU, floating-point and memory stress test',
      defaultDuration: 60,
    },
  ];

  // ── Local State ──────────────────────────────────────────────────
  let durations: Record<string, number> = $state(
    Object.fromEntries(cards.map(c => [c.testType, c.defaultDuration]))
  );

  let historyFilter: string = $state('ALL');

  const filterTabs = ['ALL', 'CPU INT', 'CPU FP', 'MEMORY', 'STABILITY'];

  const filterMap: Record<string, string | null> = {
    'ALL': null,
    'CPU INT': 'cpu_integer',
    'CPU FP': 'cpu_float',
    'MEMORY': 'memory',
    'STABILITY': 'stability',
  };

  // ── Phase 10: Baseline & Reference State ──────────────────────────
  let baselines = $state<BenchmarkBaseline[]>([]);
  let referenceScores = $state<ReferenceScore[]>([]);
  let baselinesLoading = $state(false);
  let baselineNameInput = $state('');
  let showBaselineModal = $state(false);
  let savingBaseline = $state(false);
  let baselineError = $state('');
  let pendingBaselineResult = $state<BenchmarkResult | null>(null);
  let showLeaderboard = $state(false);
  let leaderboardTest = $state<string>('cpu_integer');

  // ── Derived from stores ──────────────────────────────────────────
  const running = $derived($activeBenchmark);
  const progress = $derived($benchmarkProgress);
  const error = $derived($benchmarkError);
  const results = $derived($benchmarkResults);
  const latest = $derived($latestByTest);
  const best = $derived($bestByTest);
  const snap = $derived($snapshot);

  const activeHistoryTestType = $derived(filterMap[historyFilter]);

  const filteredHistory = $derived.by(() => {
    const testName = filterMap[historyFilter];
    const list = testName
      ? results.filter(r => normalizeBenchmarkTestType(r.test_name) === testName)
      : [...results];
    return list.sort((a, b) => b.timestamp.localeCompare(a.timestamp));
  });

  // ── Baseline derived ─────────────────────────────────────────────
  const activeBaseline = $derived(baselines.find(b => b.is_active) ?? null);

  const leaderboardEntries = $derived.by(() => {
    return referenceScores
      .filter((ref) => getScoreForTest(ref.scores, leaderboardTest) !== null)
      .sort((a, b) => {
        const scoreA = getScoreForTest(a.scores, leaderboardTest) ?? 0;
        const scoreB = getScoreForTest(b.scores, leaderboardTest) ?? 0;
        return scoreB - scoreA;
      });
  });

  const userRank = $derived.by(() => {
    const latestResult = latest.get(leaderboardTest);
    if (!latestResult) return null;
    const refs = leaderboardEntries;
    const userScore = latestResult.score;
    let rank = 1;
    for (const ref of refs) {
      const refScore = getScoreForTest(ref.scores, leaderboardTest);
      if (refScore !== null && refScore > userScore) rank++;
    }
    return rank;
  });

  // ── Load history + baselines on mount ──────────────────────────────
  $effect(() => {
    loadBenchmarkHistory();
    loadBaselines();
  });

  async function loadBaselines() {
    baselinesLoading = true;
    try {
      const [bRes, rRes] = await Promise.allSettled([
        getBenchmarkBaselines(),
        getReferenceScores()
      ]);
      if (bRes.status === 'fulfilled') baselines = bRes.value;
      if (rRes.status === 'fulfilled') referenceScores = rRes.value;
    } catch {
      // handled
    }
    baselinesLoading = false;
  }

  // ── Actions ──────────────────────────────────────────────────────
  function runTest(testType: string) {
    const dur = durations[testType] ?? 10;
    executeBenchmark(testType, dur);
  }

  function testLabel(testName: string): string {
    switch (normalizeBenchmarkTestType(testName)) {
      case 'cpu_integer': return 'CPU Integer';
      case 'cpu_float': return 'CPU Float';
      case 'memory': return 'Memory BW';
      case 'stability': return 'Stability';
      default: return testName;
    }
  }

  function formatTimestamp(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit', hour12: false,
    });
  }

  // ── Baseline Helpers ─────────────────────────────────────────────
  function getScoreForTest(scores: BenchmarkScoreSet, testType: string): number | null {
    switch (normalizeBenchmarkTestType(testType)) {
      case 'cpu_integer': return scores.cpu_integer;
      case 'cpu_float': return scores.cpu_float;
      case 'memory': return scores.memory_bandwidth_write;
      // Stability results are elapsed seconds, not temperature readings.
      case 'stability': return null;
      default: return null;
    }
  }

  function getBaselineDelta(row: BenchmarkResult): { delta: number; direction: 'up' | 'down' | 'none' } | null {
    if (!activeBaseline) return null;
    const baselineScore = getScoreForTest(activeBaseline.scores, row.test_name);
    if (baselineScore === null || baselineScore === 0) return null;
    const delta = ((row.score - baselineScore) / baselineScore) * 100;
    if (Math.abs(delta) < 0.1) return { delta: 0, direction: 'none' };
    return {
      delta,
      direction: delta > 0 ? 'up' : 'down'
    };
  }

  function startSetBaseline(row: BenchmarkResult) {
    baselineError = '';
    pendingBaselineResult = row;
    baselineNameInput = `${testLabel(row.test_name)} - ${formatTimestamp(row.timestamp)}`;
    showBaselineModal = true;
  }

  async function confirmSetBaseline() {
    if (savingBaseline || !pendingBaselineResult || !baselineNameInput.trim()) return;
    const row = pendingBaselineResult;
    const scores: BenchmarkScoreSet = {
      cpu_integer: null,
      cpu_float: null,
      memory_bandwidth_write: null,
      memory_bandwidth_read: null,
      memory_bandwidth_copy: null,
      stability_passed: null,
      stability_peak_temp: null,
      stability_throttle_events: null,
    };
    // Fill in the score for this test type
    switch (normalizeBenchmarkTestType(row.test_name)) {
      case 'cpu_integer': scores.cpu_integer = row.score; break;
      case 'cpu_float': scores.cpu_float = row.score; break;
      case 'memory': scores.memory_bandwidth_write = row.score; break;
      default: return;
    }

    const context = {
      cpu_model: snap?.cpu_info?.model_name ?? 'Unknown',
      cpu_cores: snap?.cpu_info?.physical_cores ?? 0,
      cpu_frequency_mhz: snap?.cpu_info?.base_frequency_mhz ?? 0,
      gpu_model: snap?.gpu_info?.[0]?.name ?? null,
      memory_total_gb: snap?.memory ? Math.round(snap.memory.total_bytes / (1024 * 1024 * 1024)) : 0,
      os_version: snap?.identity ? `${snap.identity.os_name} ${snap.identity.os_version}` : 'Unknown',
    };

    savingBaseline = true;
    baselineError = '';
    try {
      await createBenchmarkBaseline(
        baselineNameInput.trim(),
        JSON.stringify(scores),
        JSON.stringify(context)
      );
      await loadBaselines();
    } catch (error) {
      baselineError = String(error);
      return;
    } finally {
      savingBaseline = false;
    }
    showBaselineModal = false;
    pendingBaselineResult = null;
    baselineNameInput = '';
  }

  async function doActivateBaseline(id: string) {
    try {
      await activateBaseline(id);
      await loadBaselines();
    } catch {
      // handled
    }
  }

  async function doDeleteBaseline(id: string) {
    try {
      await deleteBaseline(id);
      await loadBaselines();
    } catch {
      // handled
    }
  }

  const leaderboardTestOptions = [
    { value: 'cpu_integer', label: 'CPU Integer' },
    { value: 'cpu_float', label: 'CPU Float' },
    { value: 'memory', label: 'Memory BW' },
  ];
</script>

<div class="page-benchmarks">
  <!-- Header -->
  <div class="bench-header animate-in" style="animation-delay: 0ms;">
    <div>
      <h2 class="view-title">Benchmark Arena</h2>
      <p class="view-subtitle">Performance benchmarking suite with real workloads</p>
    </div>
    <div class="bench-header-right">
      {#if error}
        <span class="bench-error">{error}</span>
      {/if}
      <button
        class="btn"
        class:btn-primary={showLeaderboard}
        onclick={() => showLeaderboard = !showLeaderboard}
      >
        {showLeaderboard ? 'Hide Leaderboard' : 'Leaderboard'}
      </button>
    </div>
  </div>

  <!-- Active Baseline Indicator -->
  {#if activeBaseline}
    <div class="baseline-indicator animate-in" style="animation-delay: 50ms;">
      <span class="baseline-indicator-label">Active Baseline:</span>
      <span class="baseline-indicator-name">{activeBaseline.name}</span>
      <span class="baseline-indicator-date">{formatTimestamp(activeBaseline.created_at)}</span>
      <span class="baseline-indicator-dot"></span>
    </div>
  {/if}

  <!-- Main Layout with optional Leaderboard sidebar -->
  <div class="bench-layout" class:with-sidebar={showLeaderboard}>
    <!-- Main Column -->
    <div class="bench-main">
      <!-- Benchmark Grid (2x2) -->
      <div class="benchmark-grid">
        {#each cards as card, i}
          <div class="animate-in" style="animation-delay: {100 + i * 100}ms;">
            <BenchmarkCard
              testType={card.testType}
              title={card.title}
              description={card.description}
              icon={card.icon}
              latest={latest.get(card.testType) ?? null}
              best={best.get(card.testType) ?? null}
              running={running === card.testType}
              progress={progress}
              onRun={() => runTest(card.testType)}
              anyRunning={running !== null}
            />
          </div>
        {/each}
      </div>

      <!-- Stability Monitor Panel (visible only during stability test) -->
      {#if running === 'stability' && snap}
        <div class="glass-panel stability-monitor animate-in" style="animation-delay: 200ms;">
          <div class="panel-header">
            <span class="panel-title">{'\uD83D\uDD25'} Stability Monitor</span>
            <span class="running-badge">LIVE</span>
          </div>
          <div class="panel-body stability-grid">
            <div class="stability-metric">
              <span class="stability-label">CPU Temperature</span>
              <span class="stability-value">{snap.cpu_metrics.temperature_celsius?.toFixed(0) ?? '\u2014'}&deg;C</span>
              <ProgressBar
                value={snap.cpu_metrics.temperature_celsius ?? 0}
                max={105}
                height={6}
                color="auto"
              />
            </div>
            <div class="stability-metric">
              <span class="stability-label">CPU Usage</span>
              <span class="stability-value">{snap.cpu_metrics.global_usage_percent.toFixed(1)}%</span>
              <ProgressBar
                value={snap.cpu_metrics.global_usage_percent}
                max={100}
                height={6}
                color="neon"
              />
            </div>
            <div class="stability-metric">
              <span class="stability-label">Power Draw</span>
              <span class="stability-value">{snap.cpu_metrics.power_draw_watts?.toFixed(0) ?? '\u2014'} W</span>
              <ProgressBar
                value={snap.cpu_metrics.power_draw_watts ?? 0}
                max={250}
                height={6}
                color="warning"
              />
            </div>
          </div>
        </div>
      {/if}

      <!-- Baselines Management -->
      {#if baselines.length > 0}
        <div class="glass-panel animate-in" style="animation-delay: 350ms;">
          <div class="panel-header">
            <span class="panel-title">
              Baselines
              <span class="count-badge">{baselines.length}</span>
            </span>
          </div>
          <div class="baselines-list">
            {#each baselines as bl, i}
              <div class="baseline-row animate-in" class:baseline-active={bl.is_active} style="animation-delay: {370 + i * 30}ms;">
                <div class="baseline-info">
                  <span class="baseline-name">{bl.name}</span>
                  <span class="baseline-meta">
                    {bl.system_context.cpu_model} | {bl.system_context.memory_total_gb} GB | {formatTimestamp(bl.created_at)}
                  </span>
                </div>
                <div class="baseline-actions">
                  {#if bl.is_active}
                    <span class="tag tag-cyan">Active</span>
                  {:else}
                    <button class="btn btn-xs" onclick={() => doActivateBaseline(bl.id)}>Activate</button>
                  {/if}
                  <button class="btn btn-xs btn-danger" onclick={() => doDeleteBaseline(bl.id)}>Delete</button>
                </div>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      <!-- Benchmark History -->
      <div class="glass-panel animate-in" style="animation-delay: 400ms;">
        <div class="panel-header">
          <span class="panel-title">
            Benchmark History
            <span class="count-badge">{results.length}</span>
          </span>
        </div>

        <!-- Filter Tabs -->
        <div class="panel-actions">
          <div class="segmented-control">
            {#each filterTabs as tab}
              <button
                class="segmented-btn"
                class:active={historyFilter === tab}
                aria-pressed={historyFilter === tab}
                onclick={() => historyFilter = tab}
              >
                {tab}
              </button>
            {/each}
          </div>
        </div>

        <!-- History Chart -->
        {#if activeHistoryTestType}
          <div class="history-chart-wrap">
            <BenchmarkHistoryChart
              results={results}
              testType={activeHistoryTestType}
              height={220}
            />
          </div>
        {:else if results.length > 0}
          <div class="history-chart-wrap history-chart-grid">
            {#each ['cpu_integer', 'cpu_float', 'memory', 'stability'] as testType}
              {@const testResults = results.filter(r => normalizeBenchmarkTestType(r.test_name) === testType)}
              {#if testResults.length > 0}
                <div class="history-chart-mini">
                  <BenchmarkHistoryChart
                    results={results}
                    {testType}
                    height={160}
                  />
                </div>
              {/if}
            {/each}
          </div>
        {/if}

        <!-- Comparison Chart (when viewing single test with baseline) -->
        {#if activeHistoryTestType && activeBaseline}
          {@const latestResult = latest.get(activeHistoryTestType)}
          {@const baselineScore = getScoreForTest(activeBaseline.scores, activeHistoryTestType)}
          {@const closestRef = referenceScores.find(r => {
            const s = getScoreForTest(r.scores, activeHistoryTestType);
            return s !== null;
          })}
          {#if latestResult && (baselineScore !== null || closestRef)}
            {@const compMaxScore = Math.max(
              latestResult.score,
              baselineScore ?? 0,
              closestRef ? (getScoreForTest(closestRef.scores, activeHistoryTestType) ?? 0) : 0
            )}
            <div class="comparison-chart-section">
              <div class="comparison-chart-title">Score Comparison</div>
              <div class="comparison-bars">
                <!-- Your Score -->
                <div class="comparison-bar-row">
                  <span class="comparison-bar-label">Your Score</span>
                  <div class="comparison-bar-track">
                    <div
                      class="comparison-bar-fill comparison-bar-yours"
                      style="width: {compMaxScore > 0 ? (latestResult.score / compMaxScore) * 100 : 0}%;"
                    ></div>
                  </div>
                  <span class="comparison-bar-value">{latestResult.score.toLocaleString()}</span>
                </div>

                <!-- Baseline Score -->
                {#if baselineScore !== null}
                  <div class="comparison-bar-row">
                    <span class="comparison-bar-label">Baseline</span>
                    <div class="comparison-bar-track">
                      <div
                        class="comparison-bar-fill comparison-bar-baseline"
                        style="width: {compMaxScore > 0 ? (baselineScore / compMaxScore) * 100 : 0}%;"
                      ></div>
                    </div>
                    <span class="comparison-bar-value">{baselineScore.toLocaleString()}</span>
                  </div>
                {/if}

                <!-- Reference Hardware -->
                {#if closestRef}
                  {@const refScore = getScoreForTest(closestRef.scores, activeHistoryTestType) ?? 0}
                  <div class="comparison-bar-row">
                    <span class="comparison-bar-label" title={closestRef.hardware_name}>{closestRef.hardware_name}</span>
                    <div class="comparison-bar-track">
                      <div
                        class="comparison-bar-fill comparison-bar-reference"
                        style="width: {compMaxScore > 0 ? (refScore / compMaxScore) * 100 : 0}%;"
                      ></div>
                    </div>
                    <span class="comparison-bar-value">{refScore.toLocaleString()}</span>
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        {/if}

        <!-- History Table -->
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Date</th>
                <th>Test Name</th>
                <th>Score</th>
                <th>Unit</th>
                {#if activeBaseline}
                  <th>vs Baseline</th>
                {/if}
                <th>Duration</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {#each filteredHistory as row, i}
                {@const delta = getBaselineDelta(row)}
                <tr class="animate-in" style="animation-delay: {450 + i * 40}ms;">
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{formatTimestamp(row.timestamp)}</td>
                  <td>
                    <span class="tag tag-cyan">{testLabel(row.test_name)}</span>
                  </td>
                  <td class="score-cell">{row.score.toLocaleString()}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-tertiary);">{row.unit}</td>
                  {#if activeBaseline}
                    <td>
                      {#if delta}
                        <span class="delta-badge" class:delta-up={delta.direction === 'up'} class:delta-down={delta.direction === 'down'} class:delta-neutral={delta.direction === 'none'}>
                          {#if delta.direction === 'up'}
                            <span class="delta-arrow">{'\u2191'}</span>
                          {:else if delta.direction === 'down'}
                            <span class="delta-arrow">{'\u2193'}</span>
                          {/if}
                          {Math.abs(delta.delta).toFixed(1)}%
                        </span>
                      {:else}
                        <span style="color: var(--text-disabled);">&mdash;</span>
                      {/if}
                    </td>
                  {/if}
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{row.duration_secs.toFixed(1)}s</td>
                  <td>
                    {#if ['cpu_integer', 'cpu_float', 'memory'].includes(normalizeBenchmarkTestType(row.test_name))}
                      <button
                        class="btn btn-xs btn-ghost"
                        onclick={() => startSetBaseline(row)}
                        title="Set as baseline"
                      >
                        Set Baseline
                      </button>
                    {/if}
                  </td>
                </tr>
              {:else}
                <tr>
                  <td colspan={activeBaseline ? 7 : 6} style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                    No benchmark results yet. Run a test above to get started.
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    </div>

    <!-- Reference Leaderboard Sidebar -->
    {#if showLeaderboard}
      <div class="leaderboard-sidebar animate-in" style="animation-delay: 100ms;">
        <div class="glass-panel">
          <div class="panel-header">
            <span class="panel-title">Reference Leaderboard</span>
          </div>

          <!-- Test selector -->
          <div class="leaderboard-filter">
            {#each leaderboardTestOptions as opt}
              <button
                class="segmented-btn"
                class:active={leaderboardTest === opt.value}
                aria-pressed={leaderboardTest === opt.value}
                onclick={() => leaderboardTest = opt.value}
              >
                {opt.label}
              </button>
            {/each}
          </div>

          <!-- User rank -->
          {#if userRank !== null}
            <div class="leaderboard-rank">
              <span class="rank-label">Your Rank</span>
              <span class="rank-value">#{userRank}</span>
              <span class="rank-total">of {leaderboardEntries.length + 1}</span>
            </div>
          {/if}

          <!-- Reference list -->
          <div class="leaderboard-list">
            {#each leaderboardEntries as ref, i}
              {@const score = getScoreForTest(ref.scores, leaderboardTest)}
              <div class="leaderboard-entry animate-in" style="animation-delay: {120 + i * 25}ms;">
                <span class="leaderboard-pos">#{i + 1}</span>
                <div class="leaderboard-entry-info">
                  <span class="leaderboard-hw">{ref.hardware_name}</span>
                  <span class="leaderboard-source">{ref.source}</span>
                </div>
                <span class="leaderboard-score">{score?.toLocaleString() ?? '\u2014'}</span>
              </div>
            {:else}
              <div style="text-align: center; padding: 30px; color: var(--text-tertiary); font-size: var(--text-sm);">
                No reference scores available for this test.
              </div>
            {/each}
          </div>
        </div>
      </div>
    {/if}
  </div>
</div>

<!-- Baseline Name Modal -->
{#if showBaselineModal}
  <dialog class="modal modal-card" use:modal={() => { if (!savingBaseline) showBaselineModal = false; }} aria-labelledby="baseline-title">
    <form onsubmit={(e) => { e.preventDefault(); confirmSetBaseline(); }}>
      <div class="panel-header">
        <span id="baseline-title" class="panel-title">Set as Baseline</span>
      </div>
      <div class="modal-body">
        <label class="modal-label">
          <span>Baseline Name</span>
          <input
            type="text"
            class="search-input"
            bind:value={baselineNameInput}
            disabled={savingBaseline}
            placeholder="Enter a name for this baseline..."
          />
        </label>
        {#if pendingBaselineResult}
          <div class="modal-preview">
            <span class="tag tag-cyan">{testLabel(pendingBaselineResult.test_name)}</span>
            <span class="modal-preview-score">{pendingBaselineResult.score.toLocaleString()} {pendingBaselineResult.unit}</span>
          </div>
        {/if}
      </div>
      {#if baselineError}<div class="bench-error" role="alert">{baselineError}</div>{/if}
      <div class="modal-footer">
        <button class="btn" type="button" disabled={savingBaseline} onclick={() => showBaselineModal = false}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={savingBaseline || !baselineNameInput.trim()}>
          {savingBaseline ? 'Saving…' : 'Create Baseline'}
        </button>
      </div>
    </form>
  </dialog>
{/if}

<style>
  .page-benchmarks {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  .bench-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .bench-header-right {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .view-title {
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
  }

  .view-subtitle {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-top: var(--space-1);
  }

  .bench-error {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--red);
    padding: var(--space-2) var(--space-3);
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.3);
    border-radius: var(--radius-md);
  }

  /* ── Layout with sidebar ──────────────────────────────────────── */
  .bench-layout {
    display: flex;
    gap: var(--space-4);
  }

  .bench-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  /* ── Baseline Indicator ────────────────────────────────────────── */
  .baseline-indicator {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: rgba(0, 255, 213, 0.05);
    border: 1px solid rgba(0, 255, 213, 0.15);
    border-radius: var(--radius-md);
  }

  .baseline-indicator-label {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    font-weight: 600;
  }

  .baseline-indicator-name {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--cyan);
  }

  .baseline-indicator-date {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    margin-left: auto;
  }

  .baseline-indicator-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--cyan);
    box-shadow: 0 0 6px rgba(0, 255, 213, 0.5);
    animation: pulse 2s ease-in-out infinite;
  }

  /* ── Benchmark Grid (2x2) ────────────────────────────────────── */
  .benchmark-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-4);
  }

  @media (max-width: 768px) {
    .benchmark-grid {
      grid-template-columns: 1fr;
    }
  }

  /* ── Stability Monitor ────────────────────────────────────────── */
  .stability-monitor {
    border-color: rgba(131, 238, 213, 0.3);
    box-shadow: 0 0 20px rgba(131, 238, 213, 0.08);
  }

  .stability-monitor .running-badge {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    color: var(--cyan);
    padding: 2px 8px;
    background: rgba(131, 238, 213, 0.1);
    border-radius: 9999px;
    animation: pulse 1.5s ease-in-out infinite;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.5; }
  }

  .stability-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--space-4);
  }

  @media (max-width: 640px) {
    .stability-grid {
      grid-template-columns: 1fr;
    }
  }

  .stability-metric {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .stability-label {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    font-family: var(--font-mono);
  }

  .stability-value {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
    color: var(--text-primary);
  }

  /* ── Baselines List ────────────────────────────────────────────── */
  .baselines-list {
    padding: var(--space-2) var(--space-3);
  }

  .baseline-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .baseline-row:hover {
    background: rgba(255, 255, 255, 0.03);
  }

  .baseline-active {
    border-left: 3px solid var(--cyan);
    background: rgba(0, 255, 213, 0.03);
  }

  .baseline-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .baseline-name {
    font-weight: 600;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .baseline-meta {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .baseline-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .btn-xs {
    padding: 2px 8px;
    font-size: 10px;
    font-family: var(--font-mono);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .btn-danger {
    color: var(--red, #ef4444);
    border-color: rgba(239, 68, 68, 0.3);
  }

  .btn-danger:hover {
    background: rgba(239, 68, 68, 0.1);
  }

  .btn-ghost {
    background: transparent;
    border-color: var(--border-subtle);
    color: var(--text-secondary);
  }

  .btn-ghost:hover {
    color: var(--cyan);
    border-color: rgba(0, 255, 213, 0.3);
  }

  /* ── Delta Badges ──────────────────────────────────────────────── */
  .delta-badge {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 8px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    border-radius: var(--radius-full);
  }

  .delta-up {
    background: rgba(34, 197, 94, 0.15);
    color: #22c55e;
    border: 1px solid rgba(34, 197, 94, 0.25);
  }

  .delta-down {
    background: rgba(239, 68, 68, 0.15);
    color: #ef4444;
    border: 1px solid rgba(239, 68, 68, 0.25);
  }

  .delta-neutral {
    background: rgba(156, 163, 175, 0.1);
    color: #9ca3af;
    border: 1px solid rgba(156, 163, 175, 0.2);
  }

  .delta-arrow {
    font-size: 12px;
    line-height: 1;
  }

  /* ── Comparison Bars ───────────────────────────────────────────── */
  .comparison-chart-section {
    padding: 0 var(--space-4) var(--space-4);
  }

  .comparison-chart-title {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin-bottom: var(--space-3);
  }

  .comparison-bars {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .comparison-bar-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .comparison-bar-label {
    width: 120px;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-secondary);
    text-align: right;
    flex-shrink: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .comparison-bar-track {
    flex: 1;
    height: 20px;
    background: rgba(255, 255, 255, 0.04);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .comparison-bar-fill {
    height: 100%;
    border-radius: var(--radius-sm);
    transition: width 0.6s var(--ease-smooth);
    min-width: 2px;
  }

  .comparison-bar-yours {
    background: linear-gradient(90deg, var(--cyan), rgba(0, 255, 213, 0.6));
  }

  .comparison-bar-baseline {
    background: linear-gradient(90deg, #f59e0b, rgba(245, 158, 11, 0.6));
  }

  .comparison-bar-reference {
    background: linear-gradient(90deg, #8b5cf6, rgba(139, 92, 246, 0.6));
  }

  .comparison-bar-value {
    width: 80px;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 700;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  /* ── History Chart ─────────────────────────────────────────────── */
  .history-chart-wrap {
    padding: 0 var(--space-3) var(--space-3);
  }

  .history-chart-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-3);
  }

  .history-chart-mini {
    min-width: 0;
  }

  /* ── History Table ─────────────────────────────────────────────── */
  .table-wrap {
    overflow-x: auto;
    overflow-y: auto;
    max-height: 420px;
  }

  .score-cell {
    font-family: var(--font-display);
    font-weight: 700;
    color: var(--cyan);
  }

  .segmented-control {
    margin-bottom: var(--space-3);
  }

  /* ── Leaderboard Sidebar ───────────────────────────────────────── */
  .leaderboard-sidebar {
    width: 320px;
    flex-shrink: 0;
  }

  .leaderboard-filter {
    display: flex;
    gap: 2px;
    padding: var(--space-2) var(--space-3);
  }

  .leaderboard-rank {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    background: rgba(0, 255, 213, 0.05);
    border-top: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
  }

  .rank-label {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    font-weight: 600;
  }

  .rank-value {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 900;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
  }

  .rank-total {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .leaderboard-list {
    max-height: 500px;
    overflow-y: auto;
    padding: var(--space-2) 0;
  }

  .leaderboard-entry {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .leaderboard-entry:hover {
    background: rgba(255, 255, 255, 0.03);
  }

  .leaderboard-pos {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 700;
    color: var(--text-tertiary);
    width: 28px;
    flex-shrink: 0;
  }

  .leaderboard-entry-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .leaderboard-hw {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .leaderboard-source {
    font-family: var(--font-mono);
    font-size: 9px;
    color: var(--text-disabled);
  }

  .leaderboard-score {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 700;
    color: var(--cyan);
    flex-shrink: 0;
  }

  /* ── Modal ─────────────────────────────────────────────────────── */
  .modal-card {
    width: 420px;
    max-width: 90vw;
  }

  .modal-body {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .modal-label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    font-weight: 600;
  }

  .modal-preview {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: rgba(255, 255, 255, 0.03);
    border-radius: var(--radius-md);
  }

  .modal-preview-score {
    font-family: var(--font-display);
    font-weight: 700;
    color: var(--cyan);
    margin-left: auto;
  }

  .modal-footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  .search-input {
    width: 100%;
    padding: 8px 14px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .search-input::placeholder {
    color: var(--text-disabled);
  }

  .search-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 8px rgba(0, 255, 213, 0.15);
  }

  /* ── Responsive ────────────────────────────────────────────────── */
  @media (max-width: 1200px) {
    .bench-layout.with-sidebar {
      flex-direction: column;
    }

    .leaderboard-sidebar {
      width: 100%;
    }
  }

  @media (max-width: 768px) {
    .bench-header {
      flex-direction: column;
      align-items: flex-start;
      gap: var(--space-2);
    }

    .bench-header-right {
      width: 100%;
      justify-content: flex-end;
    }

    .comparison-bar-label {
      width: 80px;
      font-size: 10px;
    }

    .comparison-bar-value {
      width: 60px;
    }
  }
</style>
