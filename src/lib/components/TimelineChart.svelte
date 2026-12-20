<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Chart, registerables } from 'chart.js';

  Chart.register(...registerables);

  interface DataSeries {
    label: string;
    data: number[];
    color: string;
    yAxisID?: string;
    fill?: boolean;
    borderDash?: number[];
  }

  interface ChartMarker {
    index: number;    // Index into the labels array
    color: string;    // Marker color
    label: string;    // Tooltip text
  }

  interface Props {
    labels?: string[];
    series?: DataSeries[];
    height?: number;
    yAxes?: { id: string; label: string; position: 'left' | 'right'; min?: number; max?: number }[];
    markers?: ChartMarker[];
  }

  let { labels = [], series = [], height = 280, yAxes = [], markers = [] }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let chart: Chart | null = null;
  let latestMarkers: ChartMarker[] = [];
  let layoutKey = '';

  function toHexAlpha(color: string, alphaHex: string): string {
    if (/^#[0-9a-fA-F]{6}$/.test(color)) {
      return color + alphaHex;
    }
    return color;
  }

  function createGradient(ctx: CanvasRenderingContext2D, color: string): CanvasGradient | string {
    if (!/^#[0-9a-fA-F]{6}$/.test(color)) {
      return 'transparent';
    }
    const gradient = ctx.createLinearGradient(0, 0, 0, height);
    gradient.addColorStop(0, toHexAlpha(color, '4D')); // 30% opacity
    gradient.addColorStop(1, toHexAlpha(color, '00')); // 0% opacity
    return gradient;
  }

  function buildChart() {
    if (!canvasEl) return;
    const ctx = canvasEl.getContext('2d');
    if (!ctx) return;

    if (chart) chart.destroy();

    const scales: Record<string, object> = {
      x: {
        display: true,
        border: { display: false },
        grid: { color: 'rgba(255,255,255,0.04)' },
        ticks: {
          color: '#8797b3',
          font: { family: "'JetBrains Mono'", size: 10 },
          maxTicksLimit: 12,
          maxRotation: 0
        }
      }
    };

    for (const axis of yAxes) {
      scales[axis.id] = {
        position: axis.position,
        display: true,
        border: { display: false },
        grid: { color: axis.position === 'left' ? 'rgba(255,255,255,0.04)' : 'transparent' },
        ticks: { color: '#8797b3', font: { family: "'JetBrains Mono'", size: 10 } },
        min: axis.min,
        max: axis.max,
        title: { display: false }
      };
    }

    if (yAxes.length === 0) {
      scales['y'] = {
        display: true,
        border: { display: false },
        grid: { color: 'rgba(255,255,255,0.04)' },
        ticks: { color: '#8797b3', font: { family: "'JetBrains Mono'", size: 10 } },
        min: 0,
        max: 100
      };
    }

    const datasets = series.map(s => ({
      label: s.label,
      data: s.data,
      borderColor: s.color,
      backgroundColor: s.fill !== false ? createGradient(ctx, s.color) : 'transparent',
      fill: s.fill !== false,
      borderWidth: 2,
      borderDash: s.borderDash || [],
      pointRadius: 0,
      pointHoverRadius: 4,
      pointHoverBackgroundColor: s.color,
      tension: 0.4,
      yAxisID: s.yAxisID || (yAxes.length > 0 ? yAxes[0].id : 'y')
    }));

    const markerPlugin = {
      id: 'eventMarkers',
      afterDraw(chartInstance: Chart) {
        if (!latestMarkers.length) return;
        const ctx = chartInstance.ctx;
        const xAxis = chartInstance.scales['x'];
        const yAxis = chartInstance.scales['y'] ?? chartInstance.scales['y-pct'] ?? Object.values(chartInstance.scales).find(s => s.id !== 'x');
        if (!xAxis || !yAxis) return;

        for (const marker of latestMarkers) {
          const x = xAxis.getPixelForValue(marker.index);
          ctx.save();
          ctx.strokeStyle = marker.color;
          ctx.lineWidth = 1.5;
          ctx.setLineDash([4, 4]);
          ctx.beginPath();
          ctx.moveTo(x, yAxis.top);
          ctx.lineTo(x, yAxis.bottom);
          ctx.stroke();
          // Draw dot at top
          ctx.fillStyle = marker.color;
          ctx.beginPath();
          ctx.arc(x, yAxis.top + 6, 4, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
      }
    };

    chart = new Chart(ctx, {
      type: 'line',
      data: { labels, datasets },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        animation: { duration: 0 },
        interaction: {
          mode: 'index',
          intersect: false
        },
        plugins: {
          legend: { display: false },
          tooltip: {
            backgroundColor: 'rgba(17,24,39,0.95)',
            borderColor: 'rgba(0,255,212,0.3)',
            borderWidth: 1,
            titleFont: { family: "'JetBrains Mono'" },
            bodyFont: { family: "'JetBrains Mono'", size: 11 },
            padding: 10,
            displayColors: true
          }
        },
        scales
      },
      plugins: [markerPlugin]
    });
  }

  $effect(() => {
    latestMarkers = markers ?? [];
    const key = JSON.stringify([height, yAxes, series.map(s => [s.color, s.yAxisID, s.fill, s.borderDash])]);
    if (canvasEl) {
      if (!chart || key !== layoutKey) {
        layoutKey = key;
        buildChart();
      } else {
        chart.data.labels = labels;
        series.forEach((s, i) => {
          if (chart!.data.datasets[i]) {
            chart!.data.datasets[i].data = s.data;
            chart!.data.datasets[i].label = s.label;
          }
        });
        chart.update('none');
      }
    }
  });

  onDestroy(() => {
    if (chart) {
      chart.destroy();
      chart = null;
    }
  });
</script>

<div class="chart-container" style="height: {height}px;">
  <canvas bind:this={canvasEl}></canvas>
</div>

