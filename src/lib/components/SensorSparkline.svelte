<script lang="ts">
  interface Props {
    data?: number[];
    width?: number;
    height?: number;
    color?: string;
    showArea?: boolean;
    thresholdLine?: number | null;
    thresholdCritical?: boolean;
    extrapolationSlope?: number | null;
  }

  let {
    data = [],
    width = 120,
    height = 32,
    color = 'var(--cyan)',
    showArea = true,
    thresholdLine = null,
    thresholdCritical = false,
    extrapolationSlope = null
  }: Props = $props();

  const uid = $props.id();
  const gradientId = $derived(`sparkline-grad-${uid}`);

  const plotWidth = $derived(extrapolationSlope != null ? width * 0.8 : width);
  const maxValue = $derived(Math.max(1, ...data, thresholdLine ?? 0));

  const points = $derived(
    data.map((value, index) => {
      const x = data.length > 1 ? index * (plotWidth / (data.length - 1)) : plotWidth / 2;
      const y = maxValue > 0 ? height - (value / maxValue * height) : height;
      return `${x},${y}`;
    }).join(' ')
  );

  const areaPath = $derived.by(() => {
    if (data.length < 2) return '';
    const segments = data.map((value, index) => {
      const x = index * (plotWidth / (data.length - 1));
      const y = maxValue > 0 ? height - (value / maxValue * height) : height;
      return `${x},${y}`;
    });
    return `M0,${height} L${segments.join(' L')} L${plotWidth},${height} Z`;
  });

  const thresholdY = $derived(
    thresholdLine !== null && maxValue > 0
      ? height - (thresholdLine / maxValue * height)
      : null
  );

  const thresholdColor = $derived(thresholdCritical ? 'var(--red)' : 'var(--amber)');

  // ── Extrapolation line ──────────────────────────────────────────
  const extrapolationLine = $derived.by(() => {
    if (extrapolationSlope == null || data.length < 2 || maxValue <= 0) return null;
    const lastIndex = data.length - 1;
    const x1 = lastIndex * (plotWidth / (data.length - 1));
    const y1 = height - (data[lastIndex] / maxValue * height);
    const extendX = width - plotWidth;
    const stepPx = plotWidth / (data.length - 1);
    const pixelsPerUnit = height / maxValue;
    const dy = -extrapolationSlope * (extendX / stepPx) * pixelsPerUnit;
    const x2 = x1 + extendX;
    const y2 = Math.max(0, Math.min(height, y1 + dy));
    return { x1, y1, x2, y2 };
  });
</script>

{#if data.length >= 2}
  <svg
    class="sparkline"
    {width}
    {height}
    viewBox="0 0 {width} {height}"
    preserveAspectRatio="none"
  >
    <defs>
      <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color={color} stop-opacity="0.2" />
        <stop offset="100%" stop-color={color} stop-opacity="0" />
      </linearGradient>
    </defs>

    {#if showArea}
      <path
        d={areaPath}
        fill="url(#{gradientId})"
        class="fill"
      />
    {/if}

    <polyline
      points={points}
      fill="none"
      stroke={color}
      stroke-width="1.5"
      stroke-linejoin="round"
      stroke-linecap="round"
    />

    {#if thresholdY !== null}
      <line
        x1="0"
        y1={thresholdY}
        x2={width}
        y2={thresholdY}
        stroke={thresholdColor}
        stroke-width="1"
        stroke-dasharray="3,3"
        opacity="0.7"
      />
    {/if}

    {#if extrapolationLine}
      <line
        x1={extrapolationLine.x1}
        y1={extrapolationLine.y1}
        x2={extrapolationLine.x2}
        y2={extrapolationLine.y2}
        stroke={color}
        stroke-width="1.5"
        stroke-dasharray="4 3"
        stroke-linecap="round"
        opacity="0.6"
      />
    {/if}
  </svg>
{/if}
