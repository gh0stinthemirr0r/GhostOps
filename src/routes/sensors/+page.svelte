<script lang="ts">
  import { untrack } from 'svelte';
  import SensorCategoryGroup from '$components/SensorCategoryGroup.svelte';
  import SensorSparkline from '$components/SensorSparkline.svelte';
  import TimelineChart from '$components/TimelineChart.svelte';
  import StatusDot from '$components/StatusDot.svelte';
  import { modal } from '$lib/utils/modal';
  import Activity from '@lucide/svelte/icons/activity';
  import Bolt from '@lucide/svelte/icons/bolt';
  import Fan from '@lucide/svelte/icons/fan';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Radio from '@lucide/svelte/icons/radio';
  import Timer from '@lucide/svelte/icons/timer';
  import Thermometer from '@lucide/svelte/icons/thermometer';
  import Wrench from '@lucide/svelte/icons/wrench';
  import Zap from '@lucide/svelte/icons/zap';
  import { snapshot, sensorCount, demoMode } from '$stores/telemetry';
  import { isTauri, getSensorHistory } from '$api/tauri';
  import { getSensorCorrections, setSensorCorrection, removeSensorCorrection, getThermalPredictions } from '$lib/api/tauri';
  import { sensorStatusColor } from '$lib/utils/format';
  import type { SensorReading, SensorCategory } from '$types/ghost';
  import type { SensorCorrection, ThermalPrediction } from '$lib/types/ghost';

  // ── Layout Mode ──────────────────────────────────────────────────
  const desktop = isTauri();
  type LayoutMode = 'grid' | 'list' | 'panel';
  let layoutMode = $state<LayoutMode>('grid');

  // ── Category / Status Filter ─────────────────────────────────────
  type StatusFilter = 'NORMAL' | 'WARNING' | 'CRITICAL' | 'UNKNOWN';
  type CategoryFilter = 'ALL' | SensorCategory | StatusFilter;
  let activeFilter = $state<CategoryFilter>('ALL');

  const statusFilters: StatusFilter[] = ['NORMAL', 'WARNING', 'CRITICAL', 'UNKNOWN'];
  function isStatusFilter(f: CategoryFilter): f is StatusFilter {
    return (statusFilters as string[]).includes(f);
  }
  /** Map uppercase filter key to SensorStatus value */
  function statusFilterToStatus(f: StatusFilter): string {
    return f.charAt(0) + f.slice(1).toLowerCase(); // NORMAL -> Normal, etc.
  }

  const categoryTabs: { key: CategoryFilter; label: string }[] = [
    { key: 'ALL', label: 'ALL' },
    { key: 'Temperature', label: 'TEMP' },
    { key: 'Voltage', label: 'VOLT' },
    { key: 'FanSpeed', label: 'FAN' },
    { key: 'Power', label: 'POWER' },
    { key: 'Clock', label: 'CLOCK' },
    { key: 'Utilization', label: 'UTIL' },
    { key: 'Current', label: 'CURRENT' },
    { key: 'Frequency', label: 'FREQ' },
  ];

  // ── Category definitions ─────────────────────────────────────────
  const categoryOrder: SensorCategory[] = [
    'Temperature', 'Voltage', 'FanSpeed', 'Power',
    'Clock', 'Utilization', 'Current', 'Frequency'
  ];

  const categoryMeta = {
    Temperature: { icon: Thermometer, label: 'Temperature' },
    Voltage: { icon: Zap, label: 'Voltage' },
    FanSpeed: { icon: Fan, label: 'Fan Speed' },
    Power: { icon: Bolt, label: 'Power' },
    Clock: { icon: Timer, label: 'Clock' },
    Utilization: { icon: Gauge, label: 'Utilization' },
    Current: { icon: Activity, label: 'Current' },
    Frequency: { icon: Radio, label: 'Frequency' },
  };

  // Store real sample times so browser mode can show session history without IPC.
  let recentSource = '';
  let recent = $state.raw(new Map<string, SensorReading[]>());
  const sparklineData = $derived(new Map(
    [...recent].map(([id, samples]) => [id, samples.map(s => s.value)])
  ));

  $effect(() => {
    const snap = $snapshot;
    if (!snap) return;
    const source = $demoMode ? 'demo' : 'live:' + snap.identity.machine_id;
    const prev = source === recentSource ? untrack(() => recent) : new Map<string, SensorReading[]>();
    recentSource = source;
    const next = new Map<string, SensorReading[]>();
    for (const sensor of snap.sensors) {
      const samples = prev.get(sensor.sensor_id) ?? [];
      next.set(sensor.sensor_id, samples.at(-1)?.timestamp === sensor.timestamp
        ? samples : [...samples, sensor].slice(-60));
    }
    recent = next;
  });

  // ── Summary counts ───────────────────────────────────────────────
  const totalSensors = $derived($snapshot?.sensors.length ?? 0);
  const normalCount = $derived($snapshot?.sensors.filter(s => s.status === 'Normal').length ?? 0);
  const warningCount = $derived($snapshot?.sensors.filter(s => s.status === 'Warning').length ?? 0);
  const criticalCount = $derived($snapshot?.sensors.filter(s => s.status === 'Critical').length ?? 0);
  const unknownCount = $derived($snapshot?.sensors.filter(s => s.status === 'Unknown').length ?? 0);

  // ── Phase 10: Sensor Corrections ─────────────────────────────────
  let corrections = $state<SensorCorrection[]>([]);
  let correctionsLoading = $state(false);

  // Calibration dialog
  let calibrationSensorId = $state<string | null>(null);
  let calibrationOffset = $state(0);
  let calibrationScale = $state(1.0);
  let calibrationLabel = $state('');
  let calibrationNotes = $state('');
  let calibrationSaving = $state(false);
  let calibrationError = $state('');
  const calibrationSensor = $derived($snapshot?.sensors.find(s => s.sensor_id === calibrationSensorId));
  const calibrationValid = $derived(Number.isFinite(calibrationOffset) && Number.isFinite(calibrationScale) && calibrationScale >= 0.001);

  // Corrections map for quick lookup
  const correctionsMap = $derived.by(() => {
    const map = new Map<string, SensorCorrection>();
    for (const c of corrections) {
      map.set(c.sensor_id, c);
    }
    return map;
  });

  const activeCorrectionCount = $derived(corrections.length);

  // The collector applies scale and offset before publishing a snapshot.
  // Recover the raw reading only for the preview of a proposed calibration.
  const rawValue = $derived.by(() => {
    if (!calibrationSensor) return null;
    const current = correctionsMap.get(calibrationSensor.sensor_id);
    if (!current) return calibrationSensor.value;
    const scale = current.scale_factor ?? 1;
    return scale === 0 ? null : (calibrationSensor.value - current.offset) / scale;
  });

  function hasCorrection(sensorId: string): boolean {
    return correctionsMap.has(sensorId);
  }

  // Fetch corrections
  async function loadCorrections() {
    correctionsLoading = true;
    try {
      corrections = await getSensorCorrections();
    } catch {
      corrections = [];
    }
    correctionsLoading = false;
  }

  $effect(() => {
    if (desktop) loadCorrections();
  });

  function closeCalibration() {
    if (!calibrationSaving) calibrationSensorId = null;
  }

  function openCalibration(sensorId: string) {
    calibrationError = '';
    const existing = correctionsMap.get(sensorId);
    calibrationSensorId = sensorId;
    calibrationOffset = existing?.offset ?? 0;
    calibrationScale = existing?.scale_factor ?? 1.0;
    calibrationLabel = existing?.label_override ?? '';
    calibrationNotes = existing?.notes ?? '';
  }

  async function applyCalibration() {
    if (!calibrationSensorId || calibrationSaving || !calibrationValid) return;
    calibrationError = '';
    calibrationSaving = true;
    try {
      await setSensorCorrection(
        calibrationSensorId,
        calibrationOffset,
        calibrationScale !== 1.0 ? calibrationScale : null,
        calibrationLabel.trim() || null,
        calibrationNotes.trim() || null
      );
      await loadCorrections();
      calibrationSensorId = null;
    } catch (err) {
      calibrationError = String(err);
    } finally {
      calibrationSaving = false;
    }
  }

  async function removeCalibration() {
    if (!calibrationSensorId || calibrationSaving) return;
    calibrationError = '';
    calibrationSaving = true;
    try {
      await removeSensorCorrection(calibrationSensorId);
      await loadCorrections();
      calibrationSensorId = null;
    } catch (err) {
      calibrationError = String(err);
    } finally {
      calibrationSaving = false;
    }
  }

  // ── Phase 10: Thermal Predictions ────────────────────────────────
  let thermalPredictions = $state<ThermalPrediction[]>([]);

  $effect(() => {
    if (!desktop) return;
    let cancelled = false;
    async function fetchPredictions() {
      try {
        const preds = await getThermalPredictions();
        if (!cancelled) thermalPredictions = preds;
      } catch {
        // Predictions unavailable
      }
    }
    fetchPredictions();
    const interval = setInterval(fetchPredictions, 10_000);
    return () => { cancelled = true; clearInterval(interval); };
  });

  // Prediction lookup map
  const predictionMap = $derived.by(() => {
    const map = new Map<string, ThermalPrediction>();
    for (const p of thermalPredictions) {
      map.set(p.sensor_id, p);
    }
    return map;
  });

  function getPrediction(sensorId: string): ThermalPrediction | undefined {
    return predictionMap.get(sensorId);
  }

  // Slope map for sparkline extrapolation (Temperature sensors only)
  const slopeData = $derived.by(() => {
    const map = new Map<string, number>();
    for (const p of thermalPredictions) {
      map.set(p.sensor_id, p.trend_slope);
    }
    return map;
  });

  function trendArrow(direction: string): string {
    switch (direction) {
      case 'Rising': return '\u2197';
      case 'Falling': return '\u2198';
      default: return '\u2192';
    }
  }

  function trendLabel(direction: string): string {
    switch (direction) {
      case 'Rising': return 'Rising';
      case 'Falling': return 'Falling';
      default: return 'Stable';
    }
  }

  function formatEta(minutes: number | null): string | null {
    if (minutes === null) return null;
    if (minutes < 1) return '<1 min';
    if (minutes < 60) return `~${Math.round(minutes)} min`;
    const hrs = Math.floor(minutes / 60);
    const mins = Math.round(minutes % 60);
    return `~${hrs}h ${mins}m`;
  }

  // ── Grouped sensors ──────────────────────────────────────────────
  const groupedSensors = $derived.by(() => {
    if (!$snapshot) return [];
    const groups = new Map<string, SensorReading[]>();
    for (const sensor of $snapshot.sensors) {
      if (activeFilter !== 'ALL') {
        if (isStatusFilter(activeFilter)) {
          if (sensor.status !== statusFilterToStatus(activeFilter)) continue;
        } else if (sensor.category !== activeFilter) {
          continue;
        }
      }
      const cat = sensor.category;
      if (!groups.has(cat)) groups.set(cat, []);
      groups.get(cat)!.push(sensor);
    }
    return categoryOrder
      .filter(cat => groups.has(cat))
      .map(cat => ({
        category: cat as SensorCategory,
        meta: categoryMeta[cat],
        sensors: groups.get(cat)!.sort((a, b) => a.label.localeCompare(b.label)),
        warningCount: groups.get(cat)!.filter(s => s.status === 'Warning').length,
        criticalCount: groups.get(cat)!.filter(s => s.status === 'Critical').length,
      }));
  });

  // ── Expanded sensor detail ───────────────────────────────────────
  let expandedSensorId = $state<string | null>(null);
  let detailHistory = $state<SensorReading[]>([]);
  let detailLoading = $state(false);
  let detailTimeWindow = $state<number>(1);

  const expandedSensor = $derived.by(() => {
    if (!expandedSensorId || !$snapshot) return null;
    return $snapshot.sensors.find(s => s.sensor_id === expandedSensorId) ?? null;
  });

  const samples = $derived(
    desktop ? detailHistory : (recent.get(expandedSensorId ?? '') ?? [])
  );
  const historyLabels = $derived(samples.map(s => new Date(s.timestamp).toLocaleTimeString('en-GB')));
  const historyValues = $derived(samples.map(s => s.value));
  const detailMin = $derived(samples.length ? historyValues.reduce((min, v) => Math.min(min, v)) : null);
  const detailMax = $derived(samples.length ? historyValues.reduce((max, v) => Math.max(max, v)) : null);
  const detailAvg = $derived(samples.length ? historyValues.reduce((sum, v) => sum + v, 0) / samples.length : null);

  function handleSensorClick(sensorId: string) {
    expandedSensorId = expandedSensorId === sensorId ? null : sensorId;
  }

  // Ignore late responses when another sensor or time range is selected.
  $effect(() => {
    if (!desktop || !expandedSensorId) return;
    let current = true;
    detailLoading = true;
    detailHistory = [];
    getSensorHistory(expandedSensorId, detailTimeWindow)
      .then(readings => { if (current) detailHistory = readings; })
      .catch(() => { if (current) detailHistory = []; })
      .finally(() => { if (current) detailLoading = false; });
    return () => { current = false; };
  });

  // ── Collapsed categories (for grid/panel mode) ───────────────────
  let collapsedCategories = $state<Record<string, boolean>>({});
  function toggleCategory(cat: string) {
    collapsedCategories[cat] = !collapsedCategories[cat];
  }

  // ── Sort for list mode ───────────────────────────────────────────
  let sortColumn = $state<string>('label');
  let sortAsc = $state(true);

  function sortBy(col: string) {
    if (sortColumn === col) {
      sortAsc = !sortAsc;
    } else {
      sortColumn = col;
      sortAsc = true;
    }
  }

  const allSensorsSorted = $derived.by(() => {
    if (!$snapshot) return [];
    let sensors = [...$snapshot.sensors];
    if (activeFilter !== 'ALL') {
      if (isStatusFilter(activeFilter)) {
        const statusVal = statusFilterToStatus(activeFilter);
        sensors = sensors.filter(s => s.status === statusVal);
      } else {
        sensors = sensors.filter(s => s.category === activeFilter);
      }
    }
    const dir = sortAsc ? 1 : -1;
    switch (sortColumn) {
      case 'category':
        return sensors.sort((a, b) => a.category.localeCompare(b.category) * dir);
      case 'label':
        return sensors.sort((a, b) => a.label.localeCompare(b.label) * dir);
      case 'value':
        return sensors.sort((a, b) => (a.value - b.value) * dir);
      case 'status': {
        const statusOrder: Record<string, number> = { Critical: 0, Warning: 1, Normal: 2, Unknown: 3 };
        return sensors.sort((a, b) => ((statusOrder[a.status] ?? 3) - (statusOrder[b.status] ?? 3)) * dir);
      }
      default:
        return sensors;
    }
  });

  // ── Corrections summary expanded state ───────────────────────────
  let correctionsSummaryExpanded = $state(true);

  // ── Helpers ──────────────────────────────────────────────────────
  function sensorDotStatus(status: string): 'ok' | 'warning' | 'critical' | 'unknown' {
    if (status === 'Normal') return 'ok';
    if (status === 'Warning') return 'warning';
    if (status === 'Critical') return 'critical';
    return 'unknown';
  }

  function sortArrow(col: string): string {
    if (sortColumn !== col) return '';
    return sortAsc ? ' \u25B2' : ' \u25BC';
  }

  function categoryTagClass(cat: string): string {
    switch (cat) {
      case 'Temperature': return 'tag-red';
      case 'Voltage': return 'tag-amber';
      case 'FanSpeed': return 'tag-blue';
      case 'Power': return 'tag-green';
      default: return 'tag-cyan';
    }
  }

  const timeWindows = [
    { label: '1H', hours: 1 },
    { label: '6H', hours: 6 },
    { label: '24H', hours: 24 },
    { label: '7D', hours: 168 },
  ];
</script>

{#snippet rangeControls()}
  {#if desktop}
    <div class="time-range-selector">
      {#each timeWindows as tw}
        <button class="time-range-btn" class:active={detailTimeWindow === tw.hours}
          aria-pressed={detailTimeWindow === tw.hours} onclick={() => detailTimeWindow = tw.hours}>
          {tw.label}
        </button>
      {/each}
    </div>
  {:else}
    <span class="session-label">Last {samples.length} sample{samples.length === 1 ? '' : 's'}</span>
  {/if}
{/snippet}

{#snippet calibrationButton(sensor: SensorReading)}
  {#if desktop}
    <button class="calibration-btn" class:calibration-active={hasCorrection(sensor.sensor_id)}
      aria-label="Calibrate {sensor.label}" title="Calibrate {sensor.label}" disabled={correctionsLoading}
      onclick={() => openCalibration(sensor.sensor_id)}>
      <Wrench size={14} />
    </button>
  {/if}
{/snippet}

<div class="sensors-view">
  {#if !$snapshot}
    <div class="glass-panel animate-in">
      <div class="panel-body" style="text-align: center; padding: 60px; color: var(--text-tertiary);">
        Waiting for sensor data...
      </div>
    </div>
  {:else}
    <!-- Corrections Summary Panel (Phase 10) -->
    {#if activeCorrectionCount > 0}
      <div class="glass-panel corrections-summary-panel animate-in" style="animation-delay: 0ms;">
        <div class="panel-header">
          <button class="section-toggle" aria-expanded={correctionsSummaryExpanded} onclick={() => correctionsSummaryExpanded = !correctionsSummaryExpanded}>
            <span class="panel-title">
              Active Corrections
              <span class="count-badge count-badge-cyan">{activeCorrectionCount}</span>
            </span>
            <span class="corrections-toggle" aria-hidden="true">{correctionsSummaryExpanded ? '\u25B2' : '\u25BC'}</span>
          </button>
        </div>
        {#if correctionsSummaryExpanded}
          <div class="panel-body corrections-body">
            <div class="corrections-grid">
              {#each corrections as corr}
                <div class="correction-item">
                  <span class="correction-sensor-id">{corr.sensor_id}</span>
                  <span class="correction-offset">
                    offset: <strong>{corr.offset >= 0 ? '+' : ''}{corr.offset.toFixed(2)}</strong>
                  </span>
                  {#if corr.scale_factor !== null && corr.scale_factor !== 1.0}
                    <span class="correction-scale">
                      scale: <strong>{corr.scale_factor.toFixed(3)}</strong>
                    </span>
                  {/if}
                  {#if corr.label_override}
                    <span class="correction-label-override">
                      label: <strong>{corr.label_override}</strong>
                    </span>
                  {/if}
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    <!-- Category Filter Tabs -->
    <div class="filter-tabs animate-in" style="animation-delay: 0ms;">
      {#each categoryTabs as tab}
        <button
          class="filter-tab"
          class:active={activeFilter === tab.key}
          aria-pressed={activeFilter === tab.key}
          onclick={() => activeFilter = tab.key}
        >
          {tab.label}
        </button>
      {/each}
    </div>

    <!-- Summary Bar -->
    <div class="summary-bar animate-in" style="animation-delay: 40ms;">
      <button class="summary-item" onclick={() => activeFilter = 'ALL'}>
        <span class="summary-count" style="color: var(--text-primary);">{totalSensors}</span>
        <span class="summary-label">Total</span>
      </button>
      <button class="summary-item" class:summary-active={activeFilter === 'NORMAL'} aria-pressed={activeFilter === 'NORMAL'} onclick={() => activeFilter = activeFilter === 'NORMAL' ? 'ALL' : 'NORMAL'}>
        <StatusDot status="ok" size={6} />
        <span class="summary-count" style="color: var(--green);">{normalCount}</span>
        <span class="summary-label">Normal</span>
      </button>
      <button class="summary-item" class:summary-active={activeFilter === 'WARNING'} aria-pressed={activeFilter === 'WARNING'} onclick={() => activeFilter = activeFilter === 'WARNING' ? 'ALL' : 'WARNING'}>
        <StatusDot status="warning" size={6} />
        <span class="summary-count" style="color: var(--amber);">{warningCount}</span>
        <span class="summary-label">Warning</span>
      </button>
      <button class="summary-item" class:summary-active={activeFilter === 'CRITICAL'} aria-pressed={activeFilter === 'CRITICAL'} onclick={() => activeFilter = activeFilter === 'CRITICAL' ? 'ALL' : 'CRITICAL'}>
        <StatusDot status="critical" size={6} />
        <span class="summary-count" style="color: var(--red);">{criticalCount}</span>
        <span class="summary-label">Critical</span>
      </button>
      <button class="summary-item" class:summary-active={activeFilter === 'UNKNOWN'} aria-pressed={activeFilter === 'UNKNOWN'} onclick={() => activeFilter = activeFilter === 'UNKNOWN' ? 'ALL' : 'UNKNOWN'}>
        <StatusDot status="unknown" size={6} />
        <span class="summary-count" style="color: var(--text-tertiary);">{unknownCount}</span>
        <span class="summary-label">Unknown</span>
      </button>
    </div>

    <!-- Layout Mode Toggles -->
    <div class="layout-controls animate-in" style="animation-delay: 60ms;">
      <div class="segmented-control">
        <button
          class="segmented-btn"
          class:active={layoutMode === 'grid'}
          aria-pressed={layoutMode === 'grid'}
          onclick={() => layoutMode = 'grid'}
        >
          Grid
        </button>
        <button
          class="segmented-btn"
          class:active={layoutMode === 'list'}
          aria-pressed={layoutMode === 'list'}
          onclick={() => layoutMode = 'list'}
        >
          List
        </button>
        <button
          class="segmented-btn"
          class:active={layoutMode === 'panel'}
          aria-pressed={layoutMode === 'panel'}
          onclick={() => layoutMode = 'panel'}
        >
          Panel
        </button>
      </div>
      <span style="font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-tertiary);">
        {$sensorCount} sensors
      </span>
    </div>

    <!-- ═══ GRID MODE ═══ -->
    {#if !groupedSensors.length}
      <div class="glass-panel">
        <div class="panel-body" role="status" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
          {activeFilter === 'ALL' ? 'No sensors detected' : 'No sensors match this filter'}
        </div>
      </div>
    {:else if layoutMode === 'grid'}
      {#each groupedSensors as group, gi (group.category)}
        <div class="animate-in" style="animation-delay: {80 + gi * 80}ms;">
          <SensorCategoryGroup
            category={group.meta.label}
            icon={group.meta.icon}
            selected={expandedSensorId}
            sensors={group.sensors}
            {sparklineData}
            {slopeData}
            onSensorClick={handleSensorClick}
          />

          <!-- Expanded Detail Panel (appears below the group that contains it) -->
          {#if expandedSensorId && expandedSensor && group.sensors.some(s => s.sensor_id === expandedSensorId)}
            {@const expandedPrediction = expandedSensor.category === 'Temperature' ? getPrediction(expandedSensorId) : undefined}
            <div class="detail-panel glass-panel animate-in" style="animation-delay: 0ms;">
              <div class="panel-header">
                <span class="panel-title">
                  {expandedSensor.label}
                  <span class="count-badge">{expandedSensor.value.toFixed(1)}{expandedSensor.unit}</span>
                  {#if hasCorrection(expandedSensor.sensor_id)}
                    <span class="tag tag-cyan" style="margin-left: 4px;">corrected</span>
                  {/if}
                </span>
                <div class="panel-actions">
                  {@render rangeControls()}
                  <button class="btn" onclick={() => expandedSensorId = null}>
                    Close
                  </button>
                </div>
              </div>
              <div class="panel-body">
                <div class="detail-stats">
                  <div class="detail-stat">
                    <span class="detail-stat-label">Current</span>
                    <span class="detail-stat-value" style="color: {sensorStatusColor(expandedSensor.status)};">
                      {expandedSensor.value.toFixed(1)}{expandedSensor.unit}
                    </span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Min</span>
                    <span class="detail-stat-value">
                      {detailMin !== null ? detailMin.toFixed(1) : '\u2014'}{expandedSensor.unit}
                    </span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Max</span>
                    <span class="detail-stat-value">
                      {detailMax !== null ? detailMax.toFixed(1) : '\u2014'}{expandedSensor.unit}
                    </span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Avg</span>
                    <span class="detail-stat-value">
                      {detailAvg !== null ? detailAvg.toFixed(1) : '\u2014'}{expandedSensor.unit}
                    </span>
                  </div>
                </div>

                <!-- Thermal Prediction Detail (Grid expanded) -->
                {#if expandedPrediction}
                  <div class="prediction-detail-row">
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">Slope</span>
                      <span class="prediction-detail-value">{expandedPrediction.trend_slope.toFixed(3)}/min</span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">R&sup2;</span>
                      <span class="prediction-detail-value">{expandedPrediction.r_squared.toFixed(3)}</span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">10 min</span>
                      <span class="prediction-detail-value">
                        {expandedPrediction.predicted_value_10m !== null ? expandedPrediction.predicted_value_10m.toFixed(1) + expandedSensor.unit : '\u2014'}
                      </span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">30 min</span>
                      <span class="prediction-detail-value">
                        {expandedPrediction.predicted_value_30m !== null ? expandedPrediction.predicted_value_30m.toFixed(1) + expandedSensor.unit : '\u2014'}
                      </span>
                    </div>
                  </div>
                {/if}

                {#if detailLoading}
                  <div style="text-align: center; padding: var(--space-6); color: var(--text-tertiary);">
                    Loading history...
                  </div>
                {:else if historyLabels.length > 0}
                  <TimelineChart
                    labels={historyLabels}
                    series={[
                      {
                        label: expandedSensor.label,
                        data: historyValues,
                        color: '#2de7f4',
                        yAxisID: 'y-val',
                        fill: true,
                      },
                    ]}
                    yAxes={[
                      { id: 'y-val', label: expandedSensor.unit, position: 'left' },
                    ]}
                    height={220}
                  />
                {:else}
                  <div style="text-align: center; padding: var(--space-6); color: var(--text-tertiary);">
                    No historical data available for this time window.
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      {/each}

    <!-- ═══ LIST MODE ═══ -->
    {:else if layoutMode === 'list'}
      <div class="glass-panel animate-in" style="animation-delay: 80ms;">
        <div class="panel-body" style="padding: 0; overflow-x: auto;">
          <table class="data-table">
            <thead>
              <tr>
                <th aria-sort={sortColumn === 'category' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sort-sensor" onclick={() => sortBy('category')}>Category{sortArrow('category')}</button>
                </th>
                <th aria-sort={sortColumn === 'label' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sort-sensor" onclick={() => sortBy('label')}>Label{sortArrow('label')}</button>
                </th>
                <th aria-sort={sortColumn === 'value' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sort-sensor" onclick={() => sortBy('value')}>Value{sortArrow('value')}</button>
                </th>
                <th>Unit</th>
                <th>Min</th>
                <th>Max</th>
                <th>Sparkline</th>
                <th>Critical</th>
                <th aria-sort={sortColumn === 'status' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sort-sensor" onclick={() => sortBy('status')}>Status{sortArrow('status')}</button>
                </th>
                <th>Trend</th>
                <th style="width: 36px;"></th>
              </tr>
            </thead>
            <tbody>
              {#each allSensorsSorted as sensor, i (sensor.sensor_id)}
                {@const prediction = sensor.category === 'Temperature' ? getPrediction(sensor.sensor_id) : undefined}
                <tr
                  class="sensor-line animate-in"
                  class:selected={expandedSensorId === sensor.sensor_id}
                  style="animation-delay: {100 + Math.min(i, 10) * 10}ms;"
                >
                  <td>
                    <span class="tag {categoryTagClass(sensor.category)}">
                      {sensor.category}
                    </span>
                  </td>
                  <td style="color: var(--text-primary); font-weight: 500;">
                    <button class="sensor-toggle" aria-expanded={expandedSensorId === sensor.sensor_id}
                      onclick={() => handleSensorClick(sensor.sensor_id)}>{sensor.label}</button>
                    {#if hasCorrection(sensor.sensor_id)}
                      <span class="correction-indicator" title="Correction applied">*</span>
                    {/if}
                  </td>
                  <td style="color: {sensorStatusColor(sensor.status)}; font-weight: 700;">
                    {sensor.value.toFixed(1)}
                    <!-- Trend arrow for temperature sensors -->
                    {#if prediction}
                      <span class="trend-arrow trend-{prediction.trend_direction.toLowerCase()}" title="{trendLabel(prediction.trend_direction)}">
                        {trendArrow(prediction.trend_direction)}
                      </span>
                    {/if}
                  </td>
                  <td>{sensor.unit}</td>
                  <td>{sensor.min_value !== null ? sensor.min_value.toFixed(1) : '\u2014'}</td>
                  <td>{sensor.max_value !== null ? sensor.max_value.toFixed(1) : '\u2014'}</td>
                  <td>
                    {#if sparklineData.has(sensor.sensor_id)}
                      <SensorSparkline
                        data={sparklineData.get(sensor.sensor_id) ?? []}
                        width={80}
                        height={22}
                        color={sensorStatusColor(sensor.status)}
                        showArea={false}
                        extrapolationSlope={sensor.category === 'Temperature' ? (getPrediction(sensor.sensor_id)?.trend_slope ?? null) : null}
                      />
                    {/if}
                  </td>
                  <td>{sensor.critical_threshold !== null ? sensor.critical_threshold.toFixed(1) : '\u2014'}</td>
                  <td>
                    <div style="display: flex; align-items: center; gap: 6px;">
                      <StatusDot status={sensorDotStatus(sensor.status)} size={6} />
                      {sensor.status}
                    </div>
                  </td>
                  <td>
                    <!-- ETA badges for temperature sensors -->
                    {#if prediction}
                      {#if prediction.critical_eta_minutes !== null}
                        <span class="eta-badge eta-critical">{formatEta(prediction.critical_eta_minutes)} to crit</span>
                      {:else if prediction.warning_eta_minutes !== null}
                        <span class="eta-badge eta-warning">{formatEta(prediction.warning_eta_minutes)} to warn</span>
                      {:else}
                        <span class="trend-label">{trendLabel(prediction.trend_direction)}</span>
                      {/if}
                    {/if}
                  </td>
                  <td>
                    {@render calibrationButton(sensor)}
                  </td>
                </tr>

                <!-- Inline expansion row -->
                {#if expandedSensorId === sensor.sensor_id && expandedSensor}
                  {@const expandedPrediction = expandedSensor.category === 'Temperature' ? getPrediction(expandedSensorId) : undefined}
                  <tr class="detail-row">
                    <td colspan="11">
                      <div class="detail-inline">
                        <div class="detail-stats">
                          <div class="detail-stat">
                            <span class="detail-stat-label">Current</span>
                            <span class="detail-stat-value" style="color: {sensorStatusColor(expandedSensor.status)};">
                              {expandedSensor.value.toFixed(1)}{expandedSensor.unit}
                            </span>
                          </div>
                          <div class="detail-stat">
                            <span class="detail-stat-label">Min</span>
                            <span class="detail-stat-value">{detailMin !== null ? detailMin.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                          </div>
                          <div class="detail-stat">
                            <span class="detail-stat-label">Max</span>
                            <span class="detail-stat-value">{detailMax !== null ? detailMax.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                          </div>
                          <div class="detail-stat">
                            <span class="detail-stat-label">Avg</span>
                            <span class="detail-stat-value">{detailAvg !== null ? detailAvg.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                          </div>
                        </div>

                        <!-- Thermal Prediction Detail (List expanded) -->
                        {#if expandedPrediction}
                          <div class="prediction-detail-row">
                            <div class="prediction-detail-stat">
                              <span class="prediction-detail-label">Slope</span>
                              <span class="prediction-detail-value">{expandedPrediction.trend_slope.toFixed(3)}/min</span>
                            </div>
                            <div class="prediction-detail-stat">
                              <span class="prediction-detail-label">R&sup2;</span>
                              <span class="prediction-detail-value">{expandedPrediction.r_squared.toFixed(3)}</span>
                            </div>
                            <div class="prediction-detail-stat">
                              <span class="prediction-detail-label">10 min</span>
                              <span class="prediction-detail-value">
                                {expandedPrediction.predicted_value_10m !== null ? expandedPrediction.predicted_value_10m.toFixed(1) + expandedSensor.unit : '\u2014'}
                              </span>
                            </div>
                            <div class="prediction-detail-stat">
                              <span class="prediction-detail-label">30 min</span>
                              <span class="prediction-detail-value">
                                {expandedPrediction.predicted_value_30m !== null ? expandedPrediction.predicted_value_30m.toFixed(1) + expandedSensor.unit : '\u2014'}
                              </span>
                            </div>
                          </div>
                        {/if}

                        <div class="detail-chart-area">
                          {@render rangeControls()}
                          {#if detailLoading}
                            <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">
                              Loading...
                            </div>
                          {:else if historyLabels.length > 0}
                            <TimelineChart
                              labels={historyLabels}
                              series={[{ label: expandedSensor.label, data: historyValues, color: '#2de7f4', yAxisID: 'y-val', fill: true }]}
                              yAxes={[{ id: 'y-val', label: expandedSensor.unit, position: 'left' }]}
                              height={180}
                            />
                          {:else}
                            <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">
                              No historical data.
                            </div>
                          {/if}
                        </div>
                      </div>
                    </td>
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        </div>
      </div>

    <!-- ═══ PANEL MODE ═══ -->
    {:else}
      {#each groupedSensors as group, gi (group.category)}
        <div
          class="glass-panel collapsible animate-in"
          style="animation-delay: {80 + gi * 80}ms;"
          class:collapsed={collapsedCategories[group.category]}
        >
          <div class="panel-header">
            <button class="section-toggle" aria-expanded={!collapsedCategories[group.category]} onclick={() => toggleCategory(group.category)}>
              <span class="panel-title">
                <group.meta.icon size={16} /> {group.meta.label}
                <span class="count-badge">{group.sensors.length}</span>
                {#if group.warningCount > 0}
                  <span class="tag tag-amber" style="margin-left: 4px;">{group.warningCount} warning</span>
                {/if}
                {#if group.criticalCount > 0}
                  <span class="tag tag-red" style="margin-left: 4px;">{group.criticalCount} critical</span>
                {/if}
              </span>
            </button>
          </div>
          <div class="panel-body" hidden={collapsedCategories[group.category]}>
            <div class="sensor-panel-grid">
              {#each group.sensors as sensor, si (sensor.sensor_id)}
                {@const prediction = sensor.category === 'Temperature' ? getPrediction(sensor.sensor_id) : undefined}
                <div
                  class="sensor-panel-card animate-in"
                  class:card-expanded={expandedSensorId === sensor.sensor_id}
                  style="animation-delay: {100 + gi * 80 + si * 15}ms;"
                >
                  <div class="spc-header">
                    <button class="spc-label sensor-toggle" title={sensor.label} aria-expanded={expandedSensorId === sensor.sensor_id}
                      onclick={() => handleSensorClick(sensor.sensor_id)}>{sensor.label}</button>
                    <div class="spc-header-right">
                      {@render calibrationButton(sensor)}
                      <StatusDot status={sensorDotStatus(sensor.status)} size={6} />
                    </div>
                  </div>
                  <div class="spc-value" style="color: {sensorStatusColor(sensor.status)};">
                    {sensor.value.toFixed(1)}<span class="spc-unit">{sensor.unit}</span>
                    <!-- Trend arrow for temperature sensors -->
                    {#if prediction}
                      <span class="trend-arrow trend-{prediction.trend_direction.toLowerCase()}" title="{trendLabel(prediction.trend_direction)}">
                        {trendArrow(prediction.trend_direction)}
                      </span>
                    {/if}
                  </div>
                  <!-- ETA badge for temperature sensors -->
                  {#if prediction}
                    {#if prediction.critical_eta_minutes !== null}
                      <div class="eta-badge eta-critical eta-badge-block">{formatEta(prediction.critical_eta_minutes)} to critical</div>
                    {:else if prediction.warning_eta_minutes !== null}
                      <div class="eta-badge eta-warning eta-badge-block">{formatEta(prediction.warning_eta_minutes)} to warning</div>
                    {/if}
                  {/if}
                  <div class="spc-sparkline">
                    {#if sparklineData.has(sensor.sensor_id)}
                      <SensorSparkline
                        data={sparklineData.get(sensor.sensor_id) ?? []}
                        width={160}
                        height={28}
                        color={sensorStatusColor(sensor.status)}
                        showArea={true}
                        extrapolationSlope={sensor.category === 'Temperature' ? (getPrediction(sensor.sensor_id)?.trend_slope ?? null) : null}
                      />
                    {/if}
                  </div>
                  <div class="spc-range">
                    {#if sensor.min_value !== null}
                      <span>Min: {sensor.min_value.toFixed(0)}</span>
                    {/if}
                    {#if sensor.max_value !== null}
                      <span>Max: {sensor.max_value.toFixed(0)}</span>
                    {/if}
                  </div>
                  {#if sensor.critical_threshold !== null && sensor.min_value !== null}
                    {@const range = sensor.critical_threshold - sensor.min_value}
                    {@const pos = range > 0 ? Math.min(100, Math.max(0, ((sensor.value - sensor.min_value) / range) * 100)) : 50}
                    <div class="sensor-range-bar">
                      <div class="indicator" style="left: {pos}%;"></div>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>

            <!-- Expanded detail below cards in panel mode -->
            {#if expandedSensorId && expandedSensor && group.sensors.some(s => s.sensor_id === expandedSensorId)}
              {@const expandedPrediction = expandedSensor.category === 'Temperature' ? getPrediction(expandedSensorId) : undefined}
              <div class="detail-panel-inline animate-in" style="animation-delay: 0ms;">
                <div class="detail-header-row">
                  <span class="detail-title">{expandedSensor.label}</span>
                  {@render rangeControls()}
                  <button class="btn" onclick={() => expandedSensorId = null}>
                    Close
                  </button>
                </div>
                <div class="detail-stats">
                  <div class="detail-stat">
                    <span class="detail-stat-label">Current</span>
                    <span class="detail-stat-value" style="color: {sensorStatusColor(expandedSensor.status)};">
                      {expandedSensor.value.toFixed(1)}{expandedSensor.unit}
                    </span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Min</span>
                    <span class="detail-stat-value">{detailMin !== null ? detailMin.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Max</span>
                    <span class="detail-stat-value">{detailMax !== null ? detailMax.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                  </div>
                  <div class="detail-stat">
                    <span class="detail-stat-label">Avg</span>
                    <span class="detail-stat-value">{detailAvg !== null ? detailAvg.toFixed(1) : '\u2014'}{expandedSensor.unit}</span>
                  </div>
                </div>

                <!-- Thermal Prediction Detail (Panel expanded) -->
                {#if expandedPrediction}
                  <div class="prediction-detail-row">
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">Slope</span>
                      <span class="prediction-detail-value">{expandedPrediction.trend_slope.toFixed(3)}/min</span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">R&sup2;</span>
                      <span class="prediction-detail-value">{expandedPrediction.r_squared.toFixed(3)}</span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">10 min</span>
                      <span class="prediction-detail-value">
                        {expandedPrediction.predicted_value_10m !== null ? expandedPrediction.predicted_value_10m.toFixed(1) + expandedSensor.unit : '\u2014'}
                      </span>
                    </div>
                    <div class="prediction-detail-stat">
                      <span class="prediction-detail-label">30 min</span>
                      <span class="prediction-detail-value">
                        {expandedPrediction.predicted_value_30m !== null ? expandedPrediction.predicted_value_30m.toFixed(1) + expandedSensor.unit : '\u2014'}
                      </span>
                    </div>
                  </div>
                {/if}

                {#if detailLoading}
                  <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">Loading...</div>
                {:else if historyLabels.length > 0}
                  <TimelineChart
                    labels={historyLabels}
                    series={[{ label: expandedSensor.label, data: historyValues, color: '#2de7f4', yAxisID: 'y-val', fill: true }]}
                    yAxes={[{ id: 'y-val', label: expandedSensor.unit, position: 'left' }]}
                    height={200}
                  />
                {:else}
                  <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">
                    No historical data available.
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {/each}
    {/if}
  {/if}
</div>

{#if desktop && calibrationSensor}
  <dialog class="modal modal-sm" use:modal={closeCalibration} aria-labelledby="calibration-title">
    <div class="modal-header">
      <h2 class="modal-title" id="calibration-title">Calibrate {calibrationSensor.label}</h2>
    </div>
    <form onsubmit={(e) => { e.preventDefault(); applyCalibration(); }}>
      <div class="modal-body">
        <div class="form-group">
          <label class="form-label" for="sensor-offset">Offset</label>
          <input id="sensor-offset" class="form-input" required type="number" step="any" bind:value={calibrationOffset} />
        </div>
        <div class="form-group">
          <label class="form-label" for="sensor-scale">Scale factor</label>
          <input id="sensor-scale" class="form-input" required type="number" step="any" min="0.001" bind:value={calibrationScale} />
        </div>
        <div class="form-group">
          <label class="form-label" for="sensor-label">Label override</label>
          <input id="sensor-label" class="form-input" placeholder={calibrationSensor.label} bind:value={calibrationLabel} />
        </div>
        <div class="form-group">
          <label class="form-label" for="sensor-notes">Notes</label>
          <textarea id="sensor-notes" class="form-input" rows="2" bind:value={calibrationNotes}></textarea>
        </div>
        {#if rawValue !== null}
          <div class="calibration-preview">
            Raw {rawValue.toFixed(2)}{calibrationSensor.unit}
            {#if calibrationValid}
              → <strong>{(rawValue * calibrationScale + calibrationOffset).toFixed(2)}{calibrationSensor.unit}</strong>
            {/if}
          </div>
        {/if}
        {#if calibrationError}<p role="alert" style="color: var(--red)">{calibrationError}</p>{/if}
      </div>
      <div class="modal-footer">
        {#if hasCorrection(calibrationSensor.sensor_id)}
          <button type="button" class="btn btn-danger" onclick={removeCalibration} disabled={calibrationSaving}>Remove</button>
        {/if}
        <button type="button" class="btn" onclick={closeCalibration} disabled={calibrationSaving}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={calibrationSaving || !calibrationValid}>
          {calibrationSaving ? 'Saving…' : 'Apply'}
        </button>
      </div>
    </form>
  </dialog>
{/if}

<style>
  .sensors-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  /* ── Filter Tabs ──────────────────────────────────────────────── */
  .filter-tabs {
    display: flex;
    gap: 2px;
    padding: 2px;
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    overflow-x: auto;
  }

  .filter-tab {
    padding: 6px 16px;
    border: none;
    border-radius: calc(var(--radius-md) - 2px);
    background: transparent;
    color: var(--text-tertiary);
    font-family: var(--font-display);
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    position: relative;
    white-space: nowrap;
  }

  .filter-tab:hover {
    color: var(--text-secondary);
    background: rgba(255, 255, 255, 0.03);
  }

  .filter-tab.active {
    color: var(--cyan);
    background: rgba(131, 238, 213, 0.08);
  }

  .filter-tab.active::after {
    content: '';
    position: absolute;
    bottom: 0;
    left: 20%;
    right: 20%;
    height: 2px;
    background: var(--cyan);
    border-radius: 1px;
    box-shadow: 0 0 8px var(--cyan-glow);
  }

  /* ── Summary Bar ──────────────────────────────────────────────── */
  .summary-bar {
    display: flex;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    background: var(--glass-bg);
    backdrop-filter: blur(var(--glass-blur));
    border: 1px solid var(--glass-border);
    border-radius: var(--radius-md);
  }

  .summary-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px;
    border: none;
    background: transparent;
    cursor: pointer;
    border-radius: var(--radius-sm);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .summary-item:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .summary-item.summary-active {
    background: rgba(131, 238, 213, 0.08);
    border: 1px solid rgba(131, 238, 213, 0.2);
  }

  .summary-count {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
  }

  .summary-label {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  /* ── Layout Controls ──────────────────────────────────────────── */
  .layout-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }

  /* ── Corrections Summary Panel ─────────────────────────────────── */
  .corrections-summary-panel {
    border-color: rgba(131, 238, 213, 0.15);
  }

  .corrections-toggle {
    font-size: 10px;
    color: var(--text-tertiary);
    user-select: none;
  }

  .corrections-body {
    padding: var(--space-3) var(--space-4) !important;
  }

  .corrections-grid {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .correction-item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    background: rgba(131, 238, 213, 0.04);
    border: 1px solid rgba(131, 238, 213, 0.12);
    border-radius: var(--radius-sm);
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-secondary);
  }

  .correction-sensor-id {
    color: var(--cyan);
    font-weight: 600;
  }

  .correction-offset strong,
  .correction-scale strong,
  .correction-label-override strong {
    color: var(--text-primary);
  }

  .count-badge-cyan {
    background: rgba(131, 238, 213, 0.15) !important;
    color: var(--cyan) !important;
    border-color: rgba(131, 238, 213, 0.3) !important;
  }

  .correction-indicator {
    color: var(--cyan);
    font-weight: 700;
    margin-left: 2px;
  }

  /* ── Calibration Button ────────────────────────────────────────── */
  .calibration-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-tertiary);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    position: relative;
  }

  .calibration-btn:hover {
    color: var(--cyan);
    background: rgba(131, 238, 213, 0.08);
  }

  .calibration-btn.calibration-active {
    color: var(--cyan);
  }

  .sensor-line, .sensor-panel-card { position: relative; }
  .sensor-toggle, .section-toggle, .sort-sensor {
    border: 0;
    background: none;
    text-align: inherit;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    cursor: pointer;
  }
  .section-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }
  .sensor-toggle::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 1;
  }
  .sort-sensor:hover, .sensor-toggle:hover { color: var(--cyan); }
  .calibration-btn { z-index: 2; }
  .session-label { color: var(--text-secondary); font-size: var(--text-xs); }
  .modal-body { display: grid; gap: var(--space-3); }
  .modal-footer, .panel-actions, .detail-header-row { flex-wrap: wrap; }
  .modal-title { overflow-wrap: anywhere; }

  .calibration-preview {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    padding: var(--space-2);
    background: rgba(131, 238, 213, 0.04);
    border: 1px solid rgba(131, 238, 213, 0.1);
    border-radius: var(--radius-sm);
    margin: var(--space-3) 0;
    text-align: center;
  }

  .calibration-preview strong {
    color: var(--cyan);
    font-weight: 700;
  }

  .trend-arrow {
    font-size: 14px;
    margin-left: 4px;
    vertical-align: middle;
  }

  .trend-arrow.trend-rising {
    color: var(--red);
  }

  .trend-arrow.trend-falling {
    color: var(--green);
  }

  .trend-arrow.trend-stable {
    color: var(--text-tertiary);
  }

  .trend-label {
    font-family: var(--font-mono);
    font-size: 9px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .eta-badge {
    display: inline-block;
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 600;
    padding: 2px 6px;
    border-radius: 3px;
    white-space: nowrap;
  }

  .eta-badge-block {
    display: block;
    text-align: center;
    margin: var(--space-1) 0;
  }

  .eta-warning {
    background: rgba(245, 158, 11, 0.15);
    color: var(--amber);
    border: 1px solid rgba(245, 158, 11, 0.3);
  }

  .eta-critical {
    background: rgba(239, 68, 68, 0.15);
    color: var(--red);
    border: 1px solid rgba(239, 68, 68, 0.3);
    animation: eta-pulse 2s ease-in-out infinite;
  }

  @keyframes eta-pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.6; }
  }

  /* ── Prediction Detail Row ─────────────────────────────────────── */
  .prediction-detail-row {
    display: flex;
    gap: var(--space-3);
    margin-bottom: var(--space-4);
    padding: var(--space-3);
    background: rgba(131, 238, 213, 0.03);
    border: 1px solid rgba(131, 238, 213, 0.1);
    border-radius: var(--radius-sm);
  }

  .prediction-detail-stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    flex: 1;
  }

  .prediction-detail-label {
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 600;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .prediction-detail-value {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--text-primary);
  }

  /* ── Detail Panel (Grid mode) ─────────────────────────────────── */
  .detail-panel {
    margin-top: var(--space-3);
    border-color: rgba(131, 238, 213, 0.2);
  }

  .detail-stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: var(--space-3);
    margin-bottom: var(--space-4);
  }

  .detail-stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .detail-stat-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .detail-stat-value {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
    color: var(--text-primary);
  }

  /* ── Detail inline (List mode) ────────────────────────────────── */
  .detail-row td {
    padding: 0 !important;
    border-bottom: 2px solid rgba(131, 238, 213, 0.15) !important;
    background: rgba(131, 238, 213, 0.02) !important;
  }

  .detail-inline {
    padding: var(--space-4);
  }

  .detail-chart-area {
    margin-top: var(--space-3);
  }

  /* ── Detail inline (Panel mode) ───────────────────────────────── */
  .detail-panel-inline {
    margin-top: var(--space-4);
    padding: var(--space-4);
    background: rgba(131, 238, 213, 0.02);
    border: 1px solid rgba(131, 238, 213, 0.15);
    border-radius: var(--radius-md);
  }

  .detail-header-row {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-4);
  }

  .detail-title {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cyan);
    flex: 1;
  }

  /* ── Panel mode: card grid ────────────────────────────────────── */
  .sensor-panel-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--space-3);
  }

  .sensor-panel-card {
    padding: var(--space-3) var(--space-4);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    transition: all 200ms var(--ease-smooth);
    cursor: pointer;
  }

  .sensor-panel-card:hover {
    border-color: rgba(131, 238, 213, 0.2);
    background: rgba(131, 238, 213, 0.02);
  }

  .sensor-panel-card.card-expanded {
    border-color: var(--cyan);
    box-shadow: 0 0 12px rgba(131, 238, 213, 0.1);
  }

  .spc-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: var(--space-2);
  }

  .spc-header-right {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .spc-label {
    font-size: var(--text-xs);
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 140px;
  }

  .spc-value {
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 700;
    line-height: 1.2;
    margin-bottom: var(--space-1);
  }

  .spc-unit {
    font-size: var(--text-sm);
    font-weight: 400;
    margin-left: 2px;
  }

  .spc-sparkline {
    margin: var(--space-2) 0;
    overflow: hidden;
  }

  .spc-range {
    display: flex;
    gap: var(--space-3);
    font-size: 9px;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
  }

  @media (max-width: 1279px) {
    .sensor-panel-grid {
      grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    }

    .detail-stats {
      grid-template-columns: repeat(2, 1fr);
    }

    .summary-bar {
      flex-wrap: wrap;
    }

    .prediction-detail-row {
      flex-wrap: wrap;
    }
  }

  @media (max-width: 1023px) {
    .filter-tabs { overflow-x: auto; }
    .summary-bar { gap: var(--space-2); padding: var(--space-2); }
    .summary-item { padding-inline: var(--space-2); }
    .layout-controls { flex-wrap: wrap; gap: var(--space-2); }
    .filter-tab { padding-inline: var(--space-3); }

    .detail-stats {
      grid-template-columns: 1fr 1fr;
    }

    .panel-header { flex-wrap: wrap; gap: var(--space-2); }
  }
</style>
