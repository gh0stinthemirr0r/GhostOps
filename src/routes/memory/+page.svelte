<script lang="ts">
  import GaugeRing from '$components/GaugeRing.svelte';
  import TimelineChart from '$components/TimelineChart.svelte';
  import {
    snapshot, memoryHistory, memUsage, memUsedGb, memTotalGb
  } from '$stores/telemetry';
  import {
    formatBytes, formatPercent, statusFromPercent
  } from '$lib/utils/format';

  // Memory metrics
  const mem = $derived($snapshot?.memory ?? null);
  const usedBytes = $derived(mem?.used_bytes ?? 0);
  const totalBytes = $derived(mem?.total_bytes ?? 0);
  const availBytes = $derived(mem?.available_bytes ?? 0);
  const swapUsed = $derived(mem?.swap_used_bytes ?? 0);
  const swapTotal = $derived(mem?.swap_total_bytes ?? 0);
  const swapPercent = $derived(mem?.swap_usage_percent ?? 0);
  const pageFaults = $derived(mem?.page_faults_per_sec ?? null);
  const commitCharge = $derived(mem?.commit_charge_bytes ?? null);
  const commitLimit = $derived(mem?.commit_limit_bytes ?? null);

  // Donut chart segments
  const usedPercent = $derived(mem?.usage_percent ?? 0);
  const availPercent = $derived(totalBytes > 0 ? (availBytes / totalBytes) * 100 : 0);

  // Usage color
  const usageColor = $derived(
    usedPercent >= 90 ? 'var(--red)' :
    usedPercent >= 75 ? 'var(--amber)' :
    'var(--cyan)'
  );

  // Chart data
  const chartLabels = $derived($memoryHistory.map(h => h.time));
  const memChartData = $derived($memoryHistory.map(h => h.usage));

  // Top memory consumers (sorted by memory usage, top 10)
  const topConsumers = $derived.by(() => {
    if (!$snapshot) return [];
    return [...$snapshot.processes]
      .sort((a, b) => b.memory_bytes - a.memory_bytes)
      .slice(0, 10);
  });

  // Max memory for bar scaling
  const maxProcessMem = $derived.by(() => {
    const consumers = topConsumers;
    return consumers.length > 0 ? consumers[0].memory_bytes : 1;
  });
</script>

<div class="memory-view">
  {#if !$snapshot}
    <div class="glass-panel animate-in">
      <div class="panel-body" style="text-align: center; padding: 60px; color: var(--text-tertiary);">
        Waiting for memory data...
      </div>
    </div>
  {:else}
    <!-- Memory Overview: Donut + Breakdown -->
    <div class="mem-top-row">
      <!-- Donut Chart Placeholder -->
      <div class="glass-panel animate-in" style="animation-delay: 0ms; flex: 1;">
        <div class="panel-header">
          <span class="panel-title">Memory Composition</span>
        </div>
        <div class="panel-body">
          <div class="donut-area">
            <GaugeRing
              value={usedPercent}
              max={100}
              size={180}
              strokeWidth={20}
              color={usageColor}
              label="USED"
              unit="%"
            />
            <div class="donut-legend">
              <div class="legend-item">
                <span class="legend-dot" style="background: var(--cyan);"></span>
                <span class="legend-label">Used</span>
                <span class="legend-value">{formatBytes(usedBytes)}</span>
              </div>
              <div class="legend-item">
                <span class="legend-dot" style="background: var(--text-disabled);"></span>
                <span class="legend-label">Available</span>
                <span class="legend-value">{formatBytes(availBytes)}</span>
              </div>
              {#if swapTotal > 0}
                <div class="legend-item">
                  <span class="legend-dot" style="background: var(--violet);"></span>
                  <span class="legend-label">Swap Used</span>
                  <span class="legend-value">{formatBytes(swapUsed)}</span>
                </div>
                <div class="legend-item">
                  <span class="legend-dot" style="background: var(--violet-dim);"></span>
                  <span class="legend-label">Swap Free</span>
                  <span class="legend-value">{formatBytes(swapTotal - swapUsed)}</span>
                </div>
              {/if}
            </div>
          </div>
        </div>
      </div>

      <!-- Breakdown Metrics -->
      <div class="glass-panel animate-in" style="animation-delay: 80ms; flex: 1;">
        <div class="panel-header">
          <span class="panel-title">Breakdown</span>
        </div>
        <div class="panel-body">
          <div class="mem-metrics-stack">
            <!-- Used -->
            <div class="mem-metric-row">
              <div class="mem-metric-label">Used</div>
              <div class="mem-metric-val" style="color: {usageColor};">
                {$memUsedGb} GB
              </div>
              <div class="mem-metric-sub">{formatPercent(usedPercent)}</div>
              <div class="progress-bar" style="margin-top: 4px;">
                <div
                  class="progress-bar-fill shimmer"
                  style="width: {usedPercent}%; background: {usedPercent >= 90 ? 'var(--red)' : 'var(--gradient-neon)'};"
                ></div>
              </div>
            </div>

            <!-- Available -->
            <div class="mem-metric-row">
              <div class="mem-metric-label">Available</div>
              <div class="mem-metric-val" style="color: var(--green);">
                {(availBytes / 1073741824).toFixed(1)} GB
              </div>
              <div class="mem-metric-sub">{formatPercent(availPercent)}</div>
              <div class="progress-bar" style="margin-top: 4px;">
                <div
                  class="progress-bar-fill"
                  style="width: {availPercent}%; background: linear-gradient(90deg, var(--green), var(--cyan));"
                ></div>
              </div>
            </div>

            <!-- Swap -->
            {#if swapTotal > 0}
              <div class="mem-metric-row">
                <div class="mem-metric-label">Swap</div>
                <div class="mem-metric-val" style="color: var(--violet);">
                  {formatBytes(swapUsed)} / {formatBytes(swapTotal)}
                </div>
                <div class="mem-metric-sub">{formatPercent(swapPercent)}</div>
                <div class="progress-bar" style="margin-top: 4px;">
                  <div
                    class="progress-bar-fill"
                    style="width: {swapPercent}%; background: linear-gradient(90deg, var(--violet), var(--magenta));"
                  ></div>
                </div>
              </div>
            {/if}

            <!-- Commit Charge -->
            {#if commitCharge !== null && commitLimit !== null}
              <div class="mem-metric-row">
                <div class="mem-metric-label">Commit Charge</div>
                <div class="mem-metric-val" style="color: var(--text-secondary);">
                  {formatBytes(commitCharge)} / {formatBytes(commitLimit)}
                </div>
                <div class="mem-metric-sub">
                  {formatPercent(commitLimit > 0 ? (commitCharge / commitLimit) * 100 : 0)}
                </div>
              </div>
            {/if}

            <!-- Total -->
            <div class="mem-metric-row" style="border-top: 1px solid var(--border-default); padding-top: var(--space-3); margin-top: var(--space-2);">
              <div class="mem-metric-label">Total Physical</div>
              <div class="mem-metric-val" style="color: var(--text-primary); font-size: var(--text-xl);">
                {$memTotalGb} GB
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Historical Usage Timeline -->
    <div class="glass-panel animate-in" style="animation-delay: 160ms;">
      <div class="panel-header">
        <span class="panel-title">Usage Timeline</span>
      </div>
      <div class="panel-body">
        <TimelineChart
          labels={chartLabels}
          series={[
            { label: 'Memory Usage %', data: memChartData, color: '#83eed5', yAxisID: 'y-pct', fill: true },
          ]}
          yAxes={[
            { id: 'y-pct', label: 'Usage %', position: 'left', min: 0, max: 100 },
          ]}
          height={240}
        />
      </div>
    </div>

    <!-- Page Fault Tracking -->
    <div class="glass-panel animate-in" style="animation-delay: 240ms;">
      <div class="panel-header">
        <span class="panel-title">Page Fault Tracking</span>
      </div>
      <div class="panel-body">
        <div class="page-fault-display">
          <div class="pf-metric">
            <div class="pf-label">Page Faults / sec</div>
            <div class="pf-value" style="color: {pageFaults !== null && pageFaults > 1000 ? 'var(--amber)' : 'var(--cyan)'};">
              {#if pageFaults !== null}
                {pageFaults.toFixed(0)}
              {:else}
                &mdash;
              {/if}
            </div>
            <div class="pf-sub">
              {#if pageFaults !== null}
                {pageFaults > 1000 ? 'High page fault rate - memory pressure detected' : 'Normal page fault rate'}
              {:else}
                Data not available
              {/if}
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Top Memory Consumers -->
    <div class="glass-panel animate-in" style="animation-delay: 320ms;">
      <div class="panel-header">
        <span class="panel-title">
          Top Memory Consumers
          <span class="count-badge">{topConsumers.length}</span>
        </span>
      </div>
      <div class="panel-body" style="padding: 0;">
        {#if topConsumers.length > 0}
          <div class="consumer-list">
            {#each topConsumers as proc, i}
              {@const barWidth = maxProcessMem > 0 ? (proc.memory_bytes / maxProcessMem) * 100 : 0}
              {@const memPct = totalBytes > 0 ? (proc.memory_bytes / totalBytes) * 100 : 0}
              <div class="consumer-row animate-in" style="animation-delay: {340 + i * 30}ms;">
                <div class="consumer-rank">{i + 1}</div>
                <div class="consumer-info">
                  <div class="consumer-name">{proc.name}</div>
                  <div class="consumer-pid">PID {proc.pid}</div>
                </div>
                <div class="consumer-bar-wrap">
                  <div class="consumer-bar">
                    <div
                      class="consumer-bar-fill"
                      style="width: {barWidth}%; background: var(--gradient-neon);"
                    ></div>
                  </div>
                </div>
                <div class="consumer-mem">
                  <span class="consumer-mem-val">{formatBytes(proc.memory_bytes)}</span>
                  <span class="consumer-mem-pct">{formatPercent(memPct)}</span>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div style="text-align: center; padding: 40px; color: var(--text-tertiary);">
            No process data available
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .memory-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  .mem-top-row {
    display: flex;
    gap: var(--space-4);
  }

  .donut-area {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-6);
    padding: var(--space-4);
  }

  .donut-legend {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .legend-item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .legend-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .legend-label {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    min-width: 80px;
  }

  .legend-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-primary);
    font-weight: 600;
  }

  .mem-metrics-stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .mem-metric-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .mem-metric-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .mem-metric-val {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
  }

  .mem-metric-sub {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  /* Page fault display */
  .page-fault-display {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .pf-metric {
    text-align: center;
    padding: var(--space-4);
  }

  .pf-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
    margin-bottom: var(--space-2);
  }

  .pf-value {
    font-family: var(--font-display);
    font-size: var(--text-3xl);
    font-weight: 800;
  }

  .pf-sub {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    margin-top: var(--space-2);
  }

  /* Consumer list */
  .consumer-list {
    display: flex;
    flex-direction: column;
  }

  .consumer-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
    transition: background 200ms var(--ease-smooth);
  }

  .consumer-row:hover {
    background: rgba(131, 238, 213, 0.03);
  }

  .consumer-row:last-child {
    border-bottom: none;
  }

  .consumer-rank {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    width: 24px;
    text-align: center;
    flex-shrink: 0;
  }

  .consumer-info {
    min-width: 140px;
    flex-shrink: 0;
  }

  .consumer-name {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 140px;
  }

  .consumer-pid {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  .consumer-bar-wrap {
    flex: 1;
    min-width: 0;
  }

  .consumer-bar {
    height: 6px;
    background: rgba(255, 255, 255, 0.05);
    border-radius: var(--radius-full);
    overflow: hidden;
  }

  .consumer-bar-fill {
    height: 100%;
    border-radius: var(--radius-full);
    transition: width 800ms var(--ease-smooth);
  }

  .consumer-mem {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    flex-shrink: 0;
    min-width: 80px;
  }

  .consumer-mem-val {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
  }

  .consumer-mem-pct {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  @media (max-width: 1279px) {
    .mem-top-row {
      flex-direction: column;
    }
    .donut-area {
      flex-direction: column;
    }
  }
</style>
