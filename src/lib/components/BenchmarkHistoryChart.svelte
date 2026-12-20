<script lang="ts">
  import type { BenchmarkResult } from '$types/ghost';
  import { normalizeBenchmarkTestType } from '$lib/utils/format';
  import Chart from 'chart.js/auto';

  interface Props {
    results: BenchmarkResult[];
    testType: string;
    height?: number;
  }

  let { results, testType, height = 200 }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let chartInstance: Chart | null = null;

  const filteredResults = $derived(
    results.filter(r => normalizeBenchmarkTestType(r.test_name) === testType)
  );

  const bestScore = $derived(
    filteredResults.length > 0
      ? Math.max(...filteredResults.map(r => r.score))
      : 0
  );

  function formatDate(isoString: string): string {
    const d = new Date(isoString);
    return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  }

  function formatDuration(secs: number): string {
    if (secs < 60) return `${secs.toFixed(1)}s`;
    const mins = Math.floor(secs / 60);
    const remainder = (secs % 60).toFixed(0);
    return `${mins}m ${remainder}s`;
  }

  function buildChart() {
    if (!canvasEl) return;

    if (chartInstance) {
      chartInstance.destroy();
      chartInstance = null;
    }

    if (filteredResults.length === 0) return;

    const labels = filteredResults.map(r => formatDate(r.timestamp));
    const data = filteredResults.map(r => r.score);
    const unit = filteredResults[0]?.unit ?? '';

    // Create neon gradient for bars
    const ctx = canvasEl.getContext('2d')!;
    const gradient = ctx.createLinearGradient(0, 0, 0, height);
    gradient.addColorStop(0, 'rgba(131, 238, 213, 0.9)');
    gradient.addColorStop(1, 'rgba(168, 85, 247, 0.6)');

    const bestGradient = ctx.createLinearGradient(0, 0, 0, height);
    bestGradient.addColorStop(0, 'rgba(16, 185, 129, 1)');
    bestGradient.addColorStop(1, 'rgba(131, 238, 213, 0.8)');

    const barColors = filteredResults.map(r =>
      r.score === bestScore ? bestGradient : gradient
    );

    const borderColors = filteredResults.map(r =>
      r.score === bestScore
        ? (getComputedStyle(document.documentElement).getPropertyValue('--green').trim() || '#10b981')
        : (getComputedStyle(document.documentElement).getPropertyValue('--cyan').trim() || '#83eed5')
    );

    chartInstance = new Chart(canvasEl, {
      type: 'bar',
      data: {
        labels,
        datasets: [{
          label: 'Score',
          data,
          backgroundColor: barColors,
          borderColor: borderColors,
          borderWidth: 1,
          borderRadius: 4,
          barPercentage: 0.7,
          categoryPercentage: 0.8
        }]
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        plugins: {
          legend: {
            display: false
          },
          tooltip: {
            backgroundColor: 'rgba(17, 24, 39, 0.95)',
            borderColor: 'rgba(131, 238, 213, 0.2)',
            borderWidth: 1,
            titleColor: '#f1f5f9',
            bodyColor: '#94a3b8',
            titleFont: {
              family: "'JetBrains Mono', monospace",
              size: 12
            },
            bodyFont: {
              family: "'JetBrains Mono', monospace",
              size: 11
            },
            padding: 12,
            cornerRadius: 8,
            callbacks: {
              title: (items) => {
                const idx = items[0]?.dataIndex;
                if (idx === undefined) return '';
                return formatDate(filteredResults[idx].timestamp);
              },
              label: (item) => {
                const idx = item.dataIndex;
                const result = filteredResults[idx];
                const lines = [
                  `Score: ${result.score.toLocaleString()} ${unit}`,
                  `Duration: ${formatDuration(result.duration_secs)}`
                ];
                return lines;
              }
            }
          }
        },
        scales: {
          x: {
            grid: {
              color: 'rgba(255, 255, 255, 0.04)'
            },
            ticks: {
              color: '#64748b',
              font: {
                family: "'JetBrains Mono', monospace",
                size: 10
              },
              maxRotation: 45
            },
            border: {
              color: 'rgba(255, 255, 255, 0.06)'
            }
          },
          y: {
            grid: {
              color: 'rgba(255, 255, 255, 0.04)'
            },
            ticks: {
              color: '#64748b',
              font: {
                family: "'JetBrains Mono', monospace",
                size: 10
              },
              callback: (value) => {
                if (typeof value === 'number') return value.toLocaleString();
                return value;
              }
            },
            border: {
              color: 'rgba(255, 255, 255, 0.06)'
            },
            beginAtZero: true
          }
        }
      }
    });
  }

  $effect(() => {
    // Re-read reactive deps to track them
    void filteredResults;
    void testType;

    buildChart();

    return () => {
      if (chartInstance) {
        chartInstance.destroy();
        chartInstance = null;
      }
    };
  });
</script>

<div class="chart-wrapper" style="height: {height}px;">
  {#if filteredResults.length === 0}
    <div class="empty-state">
      <span class="empty-icon">{'\u{1F4CA}'}</span>
      <span class="empty-text">No benchmark history for this test</span>
    </div>
  {:else}
    <canvas bind:this={canvasEl}></canvas>
  {/if}
</div>

<style>
  .chart-wrapper {
    position: relative;
    width: 100%;
  }

  .chart-wrapper canvas {
    width: 100% !important;
    height: 100% !important;
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    height: 100%;
    gap: var(--space-2);
    opacity: 0.5;
  }

  .empty-icon {
    font-size: 24px;
  }

  .empty-text {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    font-family: var(--font-mono);
  }
</style>
