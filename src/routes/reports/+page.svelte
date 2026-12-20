<script lang="ts">
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import FileText from '@lucide/svelte/icons/file-text';
  import FileCode from '@lucide/svelte/icons/file-code';
  import FileJson from '@lucide/svelte/icons/file-json';
  import Sheet from '@lucide/svelte/icons/sheet';
  import { onDestroy } from 'svelte';
  import { exportHistory, activeExport, exportError, loadExportHistory, triggerExport } from '$stores/exports';
  import { formatBytes } from '$lib/utils/format';
  import { getExportSchedules, createExportSchedule, updateExportSchedule, deleteExportSchedule, runExportSchedule } from '$lib/api/tauri';
  import type { ExportSchedule } from '$lib/types/ghost';

  // ── Format Definitions ───────────────────────────────────────────
  interface FormatOption {
    id: 'csv' | 'xlsx' | 'pdf' | 'html' | 'json';
    label: string;
    desc: string;
    preview: string;
  }

  const formats: FormatOption[] = [
    {
      id: 'csv',
      label: 'CSV',
      desc: 'Flat tabular data for spreadsheets and BI tools',
      preview: 'One row per metric for CPU, GPU, memory, sensors, disks and up to 25 processes. Each row includes a timestamp.',
    },
    {
      id: 'xlsx',
      label: 'XLSX',
      desc: 'Formatted workbook with multiple sheets',
      preview: 'A workbook with a system overview, per-core CPU metrics, sensors and up to 50 processes.',
    },
    {
      id: 'pdf',
      label: 'PDF',
      desc: 'Structured printable document',
      preview: 'A printable system overview. GPU details, up to 20 sensors and disk information appear as space allows.',
    },
    {
      id: 'html',
      label: 'HTML',
      desc: 'Self-contained web report',
      preview: 'A single HTML file covering endpoint identity, CPU, GPU, memory, storage, sensors and up to 25 processes.',
    },
  ];

  // ── Local State ──────────────────────────────────────────────────
  let reportTitle: string = $state('GhostOps Endpoint Report');
  let selectedFormat: 'csv' | 'xlsx' | 'pdf' | 'html' = $state('pdf');
  let successPath: string | null = $state(null);
  let successTimeout: ReturnType<typeof setTimeout>;

  // ── Tab State ────────────────────────────────────────────────────
  let activeTab: 'on-demand' | 'scheduled' = $state('on-demand');

  // ── Scheduled Exports State ──────────────────────────────────────
  let schedules: ExportSchedule[] = $state([]);
  let schedulesLoading = $state(true);
  let schedulesError: string | null = $state(null);
  let scheduleActionError = $state('');
  let scheduleSaving = $state(false);
  let showNewScheduleForm = $state(false);
  let formStep = $state(1);
  let runningScheduleId: string | null = $state(null);

  // New schedule form fields
  let newName = $state('');
  let newScheduleType: 'interval' | 'cron' | 'onboot' = $state('interval');
  let newIntervalHours = $state(24);
  let newCronExpr = $state('0 0 * * *');
  let newFormat: 'csv' | 'xlsx' | 'pdf' | 'html' | 'json' = $state('csv');
  let newScopeCpu = $state(true);
  let newScopeGpu = $state(true);
  let newScopeMemory = $state(true);
  let newScopeDisks = $state(true);
  let newScopeNetwork = $state(true);
  let newScopeSensors = $state(true);
  let newScopeProcesses = $state(true);
  let newScopeBattery = $state(false);
  let newScopeSoftware = $state(false);
  let newScopeAlerts = $state(true);
  let newOutputDir = $state('./exports');

  // ── Derived ──────────────────────────────────────────────────────
  const history = $derived($exportHistory);
  const isExporting = $derived($activeExport);
  const error = $derived($exportError);

  const activeFormat = $derived(
    formats.find(f => f.id === selectedFormat)
  );

  const activeFormatPreview = $derived(
    activeFormat?.preview ?? ''
  );

  const sortedHistory = $derived(
    [...history].sort((a, b) => b.timestamp.localeCompare(a.timestamp))
  );

  const totalFormSteps = 6;

  // ── Load export history on mount ─────────────────────────────────
  $effect(() => {
    loadExportHistory();
    loadSchedules();
  });

  onDestroy(() => {
    if (successTimeout) clearTimeout(successTimeout);
  });

  // ── Actions ──────────────────────────────────────────────────────
  async function handleGenerate() {
    if (isExporting) return;
    clearTimeout(successTimeout);
    successPath = null;
    const path = await triggerExport(selectedFormat, reportTitle.trim() || 'GhostOps Endpoint Report');
    if (path) {
      successPath = path;
      successTimeout = setTimeout(() => { successPath = null; }, 6000);
    }
  }

  function prefillFromRecord(record: typeof history[0]) {
    reportTitle = record.title;
    const fmt = record.format.toLowerCase();
    if (fmt === 'csv' || fmt === 'xlsx' || fmt === 'pdf' || fmt === 'html') {
      selectedFormat = fmt;
    }
  }

  function formatTimestamp(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit', hour12: false,
    });
  }

  function clearHistory() {
    exportHistory.set([]);
  }

  function formatTagColor(format: string): string {
    switch (format.toLowerCase()) {
      case 'csv': return 'tag-green';
      case 'xlsx': return 'tag-blue';
      case 'pdf': return 'tag-red';
      case 'html': return 'tag-cyan';
      case 'json': return 'tag-amber';
      default: return 'tag-cyan';
    }
  }

  function formatIcon(format: string) {
    switch (format.toLowerCase()) {
      case 'csv': return Sheet;
      case 'xlsx': return FileSpreadsheet;
      case 'html': return FileCode;
      case 'json': return FileJson;
      default: return FileText;
    }
  }

  // ── Scheduled Export Functions ────────────────────────────────────

  async function loadSchedules() {
    schedulesLoading = true;
    schedulesError = null;
    try {
      schedules = await getExportSchedules();
    } catch (err) {
      schedulesError = String(err);
      console.error('[GhostOps] Failed to load schedules:', err);
    } finally {
      schedulesLoading = false;
    }
  }

  function humanReadableSchedule(s: ExportSchedule): string {
    const st = s.schedule_type;
    if (st === 'OnBoot') return 'On boot';
    if (typeof st === 'object') {
      if ('Interval' in st) {
        const h = st.Interval.hours;
        if (h === 1) return 'Every hour';
        if (h === 24) return 'Every day';
        return `Every ${h} hours`;
      }
      if ('Cron' in st) return `Cron: ${st.Cron}`;
      if ('OnAlert' in st) return `On alert (${st.OnAlert.severity}+)`;
    }
    return 'Unknown';
  }

  async function handleToggleSchedule(schedule: ExportSchedule) {
    scheduleActionError = '';
    try {
      const updated = { ...schedule, enabled: !schedule.enabled };
      await updateExportSchedule(schedule.id, updated);
      schedules = schedules.map(s =>
        s.id === schedule.id ? updated : s
      );
    } catch (err) {
      scheduleActionError = String(err);
    }
  }

  async function handleRunNow(schedule: ExportSchedule) {
    scheduleActionError = '';
    runningScheduleId = schedule.id;
    try {
      await runExportSchedule(schedule.id);
      await loadSchedules();
    } catch (err) {
      scheduleActionError = String(err);
    } finally {
      runningScheduleId = null;
    }
  }

  async function handleDeleteSchedule(schedule: ExportSchedule) {
    scheduleActionError = '';
    try {
      await deleteExportSchedule(schedule.id);
      schedules = schedules.filter(s => s.id !== schedule.id);
    } catch (err) {
      scheduleActionError = String(err);
    }
  }

  function openNewScheduleForm() {
    scheduleActionError = '';
    showNewScheduleForm = true;
    formStep = 1;
    newName = '';
    newScheduleType = 'interval';
    newIntervalHours = 24;
    newCronExpr = '0 0 * * *';
    newFormat = 'csv';
    newScopeCpu = true;
    newScopeGpu = true;
    newScopeMemory = true;
    newScopeDisks = true;
    newScopeNetwork = true;
    newScopeSensors = true;
    newScopeProcesses = true;
    newScopeBattery = false;
    newScopeSoftware = false;
    newScopeAlerts = true;
    newOutputDir = './exports';
  }

  function cancelNewSchedule() {
    showNewScheduleForm = false;
    formStep = 1;
  }

  function nextStep() {
    if (formStep < totalFormSteps) formStep++;
  }

  function prevStep() {
    if (formStep > 1) formStep--;
  }

  function buildScheduleType(): ExportSchedule['schedule_type'] {
    if (newScheduleType === 'interval') return { Interval: { hours: newIntervalHours } };
    if (newScheduleType === 'cron') return { Cron: newCronExpr };
    return 'OnBoot';
  }

  function toPascalFormat(fmt: 'csv' | 'xlsx' | 'pdf' | 'html' | 'json'): string {
    return fmt.charAt(0).toUpperCase() + fmt.slice(1);
  }

  async function handleSaveSchedule() {
    scheduleActionError = '';
    if (scheduleSaving) return;
    scheduleSaving = true;
    try {
      await createExportSchedule({
        name: newName,
        enabled: true,
        schedule_type: buildScheduleType(),
        format: toPascalFormat(newFormat),
        scope: {
          include_cpu: newScopeCpu,
          include_gpu: newScopeGpu,
          include_memory: newScopeMemory,
          include_disks: newScopeDisks,
          include_network: newScopeNetwork,
          include_sensors: newScopeSensors,
          include_processes: newScopeProcesses,
          include_battery: newScopeBattery,
          include_software_inventory: newScopeSoftware,
          include_alerts: newScopeAlerts,
          time_range_hours: null,
        },
        output_directory: newOutputDir,
        filename_template: '{name}_{date}_{time}.{ext}',
        post_actions: [],
      });
      showNewScheduleForm = false;
      formStep = 1;
      await loadSchedules();
    } catch (err) {
      scheduleActionError = String(err);
    } finally {
      scheduleSaving = false;
    }
  }

  function lastRunStatus(schedule: ExportSchedule): string {
    if (!schedule.last_run) return 'Never';
    if (schedule.last_error) return 'Error';
    return 'OK';
  }

  function lastRunStatusClass(schedule: ExportSchedule): string {
    if (!schedule.last_run) return 'status-muted';
    if (schedule.last_error) return 'status-error';
    return 'status-ok';
  }
</script>

{#snippet formatGlyph(format: string, size = 21)}
  {@const Icon = formatIcon(format)}
  <Icon {size} />
{/snippet}

<div class="page-reports">
  <!-- Tab Switcher -->
  <div class="tab-bar animate-in" style="animation-delay: 0ms;">
    <button
      class="tab-btn"
      class:active={activeTab === 'on-demand'}
      aria-pressed={activeTab === 'on-demand'}
      onclick={() => activeTab = 'on-demand'}
    >
      On-Demand Export
    </button>
    <button
      class="tab-btn"
      class:active={activeTab === 'scheduled'}
      aria-pressed={activeTab === 'scheduled'}
      onclick={() => activeTab = 'scheduled'}
    >
      Scheduled Exports
      {#if schedules.length > 0}
        <span class="tab-badge">{schedules.length}</span>
      {/if}
    </button>
  </div>

  {#if activeTab === 'on-demand'}
    <!-- ============================================================ -->
    <!-- ON-DEMAND EXPORT TAB                                          -->
    <!-- ============================================================ -->

    <!-- Export Configuration Panel -->
    <div class="glass-panel animate-in" style="animation-delay: 0ms;">
      <div class="panel-header">
        <span class="panel-title">Export Configuration</span>
      </div>
      <div class="panel-body builder-content">
        <!-- Report Title -->
        <div class="form-group">
          <label class="form-label" for="report-title">Report Title</label>
          <input
            id="report-title"
            type="text"
            class="form-input"
            bind:value={reportTitle}
            placeholder="Enter report title..."
          />
        </div>

        <!-- Format Selection (radio card group) -->
        <div class="form-group">
          <span id="report-format" class="form-label">Export Format</span>
          <div class="format-selector" role="group" aria-labelledby="report-format">
            {#each formats as fmt, i}
              <button
                class="format-card animate-in"
                class:active={selectedFormat === fmt.id}
                aria-pressed={selectedFormat === fmt.id}
                onclick={() => selectedFormat = fmt.id as any}
                style="animation-delay: {60 + i * 50}ms;"
              >
                <span class="format-icon">{@render formatGlyph(fmt.id)}</span>
                <span class="format-label">{fmt.label}</span>
                <span class="format-desc">{fmt.desc}</span>
              </button>
            {/each}
          </div>
        </div>

        <p class="preview-text" aria-live="polite">{activeFormatPreview}</p>

        <!-- Generate Button -->
        <div class="generate-row">
          <button
            class="btn btn-primary generate-btn"
            onclick={handleGenerate}
            disabled={!!isExporting}
          >
            {#if isExporting}
              <span class="spinner"></span>
              Generating...
            {:else}
              Generate Report
            {/if}
          </button>

          {#if successPath}
            <div class="success-toast animate-in" role="status">
              <span class="success-check">&#10003;</span>
              <span class="success-text">Exported to: <code>{successPath}</code></span>
            </div>
          {/if}

          {#if error}
            <div class="error-toast animate-in" role="alert">
              <span class="error-text">{error}</span>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Export History Table -->
    <div class="glass-panel animate-in" style="animation-delay: 240ms;">
      <div class="panel-header">
        <span class="panel-title">
          Export History
          <span class="count-badge">{history.length}</span>
        </span>
      </div>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>Date</th>
              <th>Format</th>
              <th>Title</th>
              <th>File Size</th>
              <th>Records</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {#if sortedHistory.length > 0}
              {#each sortedHistory as exp, i}
                <tr class="animate-in" style="animation-delay: {300 + i * 40}ms;">
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{formatTimestamp(exp.timestamp)}</td>
                  <td>
                    <span class="tag {formatTagColor(exp.format)}">{exp.format.toUpperCase()}</span>
                  </td>
                  <td style="max-width: 240px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;" title={exp.title}>{exp.title}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{formatBytes(exp.file_size_bytes)}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{exp.record_count.toLocaleString()}</td>
                  <td>
                    <button
                      class="btn re-export-btn"
                      onclick={() => prefillFromRecord(exp)}
                    >
                      Use settings
                    </button>
                  </td>
                </tr>
              {/each}
            {:else}
              <tr>
                <td colspan="6" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                  No exports yet. Generate your first report above.
                </td>
              </tr>
            {/if}
          </tbody>
        </table>
      </div>
      {#if history.length > 0}
        <div class="history-footer">
          <button class="btn btn-danger-ghost clear-history-btn" onclick={clearHistory}>
            Clear this view
          </button>
        </div>
      {/if}
    </div>

  {:else}
    <!-- ============================================================ -->
    <!-- SCHEDULED EXPORTS TAB                                         -->
    <!-- ============================================================ -->

    <!-- Schedules Table -->
    <div class="glass-panel animate-in" style="animation-delay: 60ms;">
      <div class="panel-header">
        <span class="panel-title">
          Configured Schedules
          <span class="count-badge">{schedules.length}</span>
        </span>
        <button class="btn btn-primary btn-sm" onclick={openNewScheduleForm}>
          + New Schedule
        </button>
      </div>

      {#if scheduleActionError && !showNewScheduleForm}
        <div class="error-toast" role="alert">{scheduleActionError}</div>
      {/if}
      {#if schedulesLoading}
        <div class="panel-body" style="text-align: center; padding: var(--space-6); color: var(--text-tertiary);">
          <span class="spinner"></span> Loading schedules...
        </div>
      {:else if schedulesError}
        <div class="panel-body">
          <div class="error-toast animate-in" role="alert">
            <span class="error-text">{schedulesError}</span>
          </div>
        </div>
      {:else if schedules.length === 0}
        <div class="panel-body" style="text-align: center; padding: var(--space-8); color: var(--text-tertiary);">
          <p style="font-size: var(--text-sm);">No scheduled exports configured.</p>
          <p style="font-size: var(--text-xs); margin-top: var(--space-2);">Create a schedule to automatically export reports on a recurring basis.</p>
        </div>
      {:else}
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Format</th>
                <th>Schedule</th>
                <th>Next Run</th>
                <th>Last Run / Status</th>
                <th>Enabled</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each schedules as schedule, i}
                <tr class="animate-in" style="animation-delay: {i * 40}ms;">
                  <td>
                    <span class="schedule-name">{schedule.name}</span>
                  </td>
                  <td>
                    <span class="format-icon-inline">{@render formatGlyph(schedule.format, 15)}</span>
                    <span class="tag {formatTagColor(schedule.format)}" style="font-size: 10px;">{schedule.format.toUpperCase()}</span>
                  </td>
                  <td>
                    <span class="schedule-expr">{humanReadableSchedule(schedule)}</span>
                  </td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">
                    {schedule.next_run ? formatTimestamp(schedule.next_run) : '---'}
                  </td>
                  <td>
                    <div class="last-run-cell">
                      {#if schedule.last_run}
                        <span style="font-family: var(--font-mono); font-size: var(--text-xs);">{formatTimestamp(schedule.last_run)}</span>
                      {:else}
                        <span style="color: var(--text-tertiary); font-size: var(--text-xs);">Never</span>
                      {/if}
                      <span class="last-run-status {lastRunStatusClass(schedule)}">{lastRunStatus(schedule)}</span>
                    </div>
                    {#if schedule.last_error}
                      <div class="schedule-error-hint" title={schedule.last_error}>
                        {schedule.last_error.substring(0, 40)}{schedule.last_error.length > 40 ? '...' : ''}
                      </div>
                    {/if}
                  </td>
                  <td>
                    <button
                      class="form-toggle"
                      class:active={schedule.enabled}
                      role="switch"
                      aria-checked={schedule.enabled}
                      onclick={() => handleToggleSchedule(schedule)}
                      aria-label="Enable {schedule.name}"
                    ></button>
                  </td>
                  <td>
                    <div class="schedule-actions">
                      <button
                        class="btn btn-sm"
                        onclick={() => handleRunNow(schedule)}
                        disabled={runningScheduleId === schedule.id}
                      >
                        {runningScheduleId === schedule.id ? '...' : 'Run Now'}
                      </button>
                      <button
                        class="btn btn-sm btn-danger-ghost"
                        onclick={() => handleDeleteSchedule(schedule)}
                      >
                        Delete
                      </button>
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </div>

    <!-- New Schedule Multi-Step Form -->
    {#if showNewScheduleForm}
      <div class="glass-panel animate-in" style="animation-delay: 0ms;">
        <div class="panel-header">
          <span class="panel-title">New Schedule &mdash; Step {formStep} of {totalFormSteps}</span>
          <button class="btn btn-sm" onclick={cancelNewSchedule}>Cancel</button>
        </div>
        <div class="panel-body">
          <!-- Progress bar -->
          <div class="form-progress">
            {#each Array(totalFormSteps) as _, i}
              <div
                class="form-progress-step"
                class:completed={i + 1 < formStep}
                class:current={i + 1 === formStep}
              >
                <span class="progress-step-num">{i + 1}</span>
              </div>
              {#if i < totalFormSteps - 1}
                <div class="form-progress-line" class:filled={i + 1 < formStep}></div>
              {/if}
            {/each}
          </div>

          <!-- Step 1: Name -->
          {#if formStep === 1}
            <div class="form-step">
              <label class="form-label" for="sched-name">Schedule Name</label>
              <input
                id="sched-name"
                type="text"
                class="form-input"
                bind:value={newName}
                placeholder="e.g. Daily System Report"
              />
              <span class="form-hint">Give this schedule a descriptive name.</span>
            </div>
          {/if}

          <!-- Step 2: Schedule Type -->
          {#if formStep === 2}
            <div class="form-step">
              <span id="schedule-type" class="form-label">Schedule Type</span>
              <div class="schedule-type-cards" role="group" aria-labelledby="schedule-type">
                <button
                  class="sched-type-card"
                  class:active={newScheduleType === 'interval'}
                  aria-pressed={newScheduleType === 'interval'}
                  onclick={() => newScheduleType = 'interval'}
                >
                  <span class="sched-type-title">Interval</span>
                  <span class="sched-type-desc">Run every N hours</span>
                </button>
                <button
                  class="sched-type-card"
                  class:active={newScheduleType === 'cron'}
                  aria-pressed={newScheduleType === 'cron'}
                  onclick={() => newScheduleType = 'cron'}
                >
                  <span class="sched-type-title">Cron</span>
                  <span class="sched-type-desc">Custom cron expression</span>
                </button>
                <button
                  class="sched-type-card"
                  class:active={newScheduleType === 'onboot'}
                  aria-pressed={newScheduleType === 'onboot'}
                  onclick={() => newScheduleType = 'onboot'}
                >
                  <span class="sched-type-title">On Boot</span>
                  <span class="sched-type-desc">Run once after system startup</span>
                </button>
              </div>

              {#if newScheduleType === 'interval'}
                <div class="slider-group">
                  <label class="form-label" for="interval-slider">Interval: {newIntervalHours} hour{newIntervalHours !== 1 ? 's' : ''}</label>
                  <input
                    id="interval-slider"
                    type="range"
                    class="form-range"
                    min="1"
                    max="168"
                    step="1"
                    bind:value={newIntervalHours}
                  />
                  <div class="range-labels">
                    <span>1h</span>
                    <span>24h</span>
                    <span>72h</span>
                    <span>168h</span>
                  </div>
                </div>
              {/if}

              {#if newScheduleType === 'cron'}
                <div class="form-group" style="margin-top: var(--space-3);">
                  <label class="form-label" for="cron-input">Cron Expression</label>
                  <input
                    id="cron-input"
                    type="text"
                    class="form-input mono-input"
                    bind:value={newCronExpr}
                    placeholder="0 0 * * *"
                  />
                  <span class="form-hint">Standard 5-field cron: minute hour day month weekday</span>
                </div>
              {/if}
            </div>
          {/if}

          <!-- Step 3: Format -->
          {#if formStep === 3}
            <div class="form-step">
              <span id="schedule-format" class="form-label">Export Format</span>
              <div class="format-selector format-selector-sm" role="group" aria-labelledby="schedule-format">
                {#each ['csv', 'xlsx', 'pdf', 'html', 'json'] as fmt}
                  <button
                    class="format-card format-card-sm"
                    class:active={newFormat === fmt}
                    aria-pressed={newFormat === fmt}
                    onclick={() => newFormat = fmt as any}
                  >
                    <span class="format-icon">{@render formatGlyph(fmt)}</span>
                    <span class="format-label">{fmt.toUpperCase()}</span>
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          <!-- Step 4: Scope -->
          {#if formStep === 4}
            <div class="form-step">
              <span id="report-scope" class="form-label">Report Scope</span>
              <div class="scope-grid" role="group" aria-labelledby="report-scope">
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeCpu} />
                  <span class="check-label">CPU</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeGpu} />
                  <span class="check-label">GPU</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeMemory} />
                  <span class="check-label">Memory</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeDisks} />
                  <span class="check-label">Disks</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeNetwork} />
                  <span class="check-label">Network</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeSensors} />
                  <span class="check-label">Sensors</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeProcesses} />
                  <span class="check-label">Processes</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeBattery} />
                  <span class="check-label">Battery</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeSoftware} />
                  <span class="check-label">Software</span>
                </label>
                <label class="section-check">
                  <input type="checkbox" bind:checked={newScopeAlerts} />
                  <span class="check-label">Alerts</span>
                </label>
              </div>
            </div>
          {/if}

          <!-- Step 5: Output Directory -->
          {#if formStep === 5}
            <div class="form-step">
              <label class="form-label" for="output-dir">Output Directory</label>
              <input
                id="output-dir"
                type="text"
                class="form-input mono-input"
                bind:value={newOutputDir}
                placeholder="./exports"
              />
              <span class="form-hint">Path where exported files will be saved. Relative paths are resolved from the GhostOps data directory.</span>
            </div>
          {/if}

          <!-- Step 6: Review -->
          {#if formStep === 6}
            <div class="form-step">
              <span id="schedule-review" class="form-label">Review Schedule</span>
              <div class="review-grid" role="group" aria-labelledby="schedule-review">
                <div class="review-row">
                  <span class="review-key">Name</span>
                  <span class="review-val">{newName || '(unnamed)'}</span>
                </div>
                <div class="review-row">
                  <span class="review-key">Schedule</span>
                  <span class="review-val">
                    {#if newScheduleType === 'interval'}
                      Every {newIntervalHours} hour{newIntervalHours !== 1 ? 's' : ''}
                    {:else if newScheduleType === 'cron'}
                      Cron: {newCronExpr}
                    {:else}
                      On Boot
                    {/if}
                  </span>
                </div>
                <div class="review-row">
                  <span class="review-key">Format</span>
                  <span class="review-val">
                    {@render formatGlyph(newFormat, 16)} {newFormat.toUpperCase()}
                  </span>
                </div>
                <div class="review-row">
                  <span class="review-key">Scope</span>
                  <span class="review-val review-scope-tags">
                    {#if newScopeCpu}<span class="tag tag-cyan tag-mini">CPU</span>{/if}
                    {#if newScopeGpu}<span class="tag tag-cyan tag-mini">GPU</span>{/if}
                    {#if newScopeMemory}<span class="tag tag-cyan tag-mini">MEM</span>{/if}
                    {#if newScopeDisks}<span class="tag tag-cyan tag-mini">DISK</span>{/if}
                    {#if newScopeNetwork}<span class="tag tag-cyan tag-mini">NET</span>{/if}
                    {#if newScopeSensors}<span class="tag tag-cyan tag-mini">SENS</span>{/if}
                    {#if newScopeProcesses}<span class="tag tag-cyan tag-mini">PROC</span>{/if}
                    {#if newScopeBattery}<span class="tag tag-cyan tag-mini">BAT</span>{/if}
                    {#if newScopeSoftware}<span class="tag tag-cyan tag-mini">SW</span>{/if}
                    {#if newScopeAlerts}<span class="tag tag-cyan tag-mini">ALERT</span>{/if}
                  </span>
                </div>
                <div class="review-row">
                  <span class="review-key">Output</span>
                  <span class="review-val mono">{newOutputDir}</span>
                </div>
              </div>
            </div>
          {/if}

          {#if scheduleActionError}
            <div class="error-toast" role="alert">{scheduleActionError}</div>
          {/if}

          <!-- Navigation Buttons -->
          <div class="form-nav">
            {#if formStep > 1}
              <button class="btn" onclick={prevStep} disabled={scheduleSaving}>Back</button>
            {:else}
              <div></div>
            {/if}
            {#if formStep < totalFormSteps}
              <button
                class="btn btn-primary"
                onclick={nextStep}
                disabled={(formStep === 1 && !newName.trim()) || (formStep === 2 && newScheduleType === 'cron' && !newCronExpr.trim()) || (formStep === 5 && !newOutputDir.trim())}
              >
                Next
              </button>
            {:else}
              <button
                class="btn btn-primary"
                onclick={handleSaveSchedule}
                disabled={scheduleSaving || !newName.trim()}
              >
                {scheduleSaving ? 'Saving…' : 'Save Schedule'}
              </button>
            {/if}
          </div>
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .page-reports {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  .builder-content {
    max-width: 800px;
  }

  /* ── Tab Bar ─────────────────────────────────────────────────── */
  .tab-bar {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-1);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    width: fit-content;
  }

  .tab-btn {
    padding: var(--space-2) var(--space-4);
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-tertiary);
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.04em;
    cursor: pointer;
    transition: all 200ms var(--ease-smooth);
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .tab-btn:hover {
    color: var(--text-secondary);
    background: rgba(255, 255, 255, 0.03);
  }

  .tab-btn.active {
    color: var(--cyan);
    background: rgba(131, 238, 213, 0.06);
    border-color: rgba(131, 238, 213, 0.2);
  }

  .tab-badge {
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 700;
    padding: 1px 6px;
    background: rgba(131, 238, 213, 0.12);
    color: var(--cyan);
    border-radius: var(--radius-full);
  }

  /* ── Format Cards ──────────────────────────────────────────────── */
  .format-selector {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: var(--space-2);
  }

  .format-selector-sm {
    grid-template-columns: repeat(5, 1fr);
  }

  @media (max-width: 640px) {
    .format-selector {
      grid-template-columns: repeat(2, 1fr);
    }
    .format-selector-sm {
      grid-template-columns: repeat(3, 1fr);
    }
  }

  .format-card {
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--bg-primary);
    color: var(--text-secondary);
    cursor: pointer;
    transition: all 200ms var(--ease-smooth);
    text-align: center;
  }

  .format-card:hover {
    border-color: rgba(131, 238, 213, 0.3);
    background: rgba(131, 238, 213, 0.03);
  }

  .format-card.active {
    border-color: var(--cyan);
    background: rgba(131, 238, 213, 0.08);
    color: var(--cyan);
    box-shadow: 0 0 16px rgba(131, 238, 213, 0.15), 0 0 32px rgba(131, 238, 213, 0.05);
  }

  .format-card-sm {
    padding: var(--space-2) var(--space-3);
  }

  .format-label {
    display: block;
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
    margin-bottom: 4px;
  }

  .format-desc {
    display: block;
    font-size: var(--text-xs);
    color: var(--text-secondary);
    line-height: 1.4;
  }

  /* ── Sections ──────────────────────────────────────────────────── */
  .scope-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .section-check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    cursor: pointer;
    transition: background 150ms var(--ease-smooth);
  }

  .section-check:hover {
    background: rgba(255, 255, 255, 0.03);
  }

  .section-check input[type="checkbox"] {
    accent-color: var(--cyan);
    width: 16px;
    height: 16px;
  }

  .check-label {
    font-size: var(--text-sm);
    color: var(--text-primary);
  }

  /* ── Generate Row ──────────────────────────────────────────────── */
  .generate-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .generate-btn {
    min-width: 180px;
    justify-content: center;
    padding: var(--space-3) var(--space-5);
    font-size: var(--text-md);
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  .spinner {
    display: inline-block;
    width: 14px;
    height: 14px;
    border: 2px solid rgba(131, 238, 213, 0.3);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .success-toast {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: rgba(16, 185, 129, 0.1);
    border: 1px solid rgba(16, 185, 129, 0.3);
    border-radius: var(--radius-md);
  }

  .success-check {
    color: var(--green);
    font-size: var(--text-lg);
    font-weight: 700;
  }

  .success-text {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-secondary);
  }

  .success-text code {
    color: var(--green);
    background: rgba(16, 185, 129, 0.1);
    padding: 1px 6px;
    border-radius: 3px;
  }

  .error-toast {
    padding: var(--space-2) var(--space-3);
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.3);
    border-radius: var(--radius-md);
  }

  .error-text {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--red);
  }

  /* ── Format Preview ────────────────────────────────────────────── */
  .preview-text {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    line-height: 1.7;
    margin-bottom: var(--space-3);
  }

  /* ── History Table ─────────────────────────────────────────────── */
  .table-wrap {
    overflow-x: auto;
    overflow-y: auto;
    max-height: 420px;
  }

  .re-export-btn {
    padding: 2px 10px;
    font-size: 10px;
    white-space: nowrap;
  }

  /* ── Shared ────────────────────────────────────────────────────── */
  .form-group {
    margin-bottom: var(--space-4);
  }

  .form-label {
    display: block;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    margin-bottom: var(--space-2);
  }

  .form-input {
    width: 100%;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    box-sizing: border-box;
  }

  .form-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .mono-input {
    font-family: var(--font-mono);
  }

  .form-hint {
    display: block;
    margin-top: var(--space-1);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  /* ── Format Icon ─────────────────────────────────────────────── */
  .format-icon {
    display: flex;
    justify-content: center;
    font-size: 1.6rem;
    line-height: 1;
    margin-bottom: 4px;
  }

  .format-icon-inline {
    font-size: 1rem;
    vertical-align: middle;
    margin-right: 4px;
  }

  /* ── Clear History Button ────────────────────────────────────── */
  .history-footer {
    display: flex;
    justify-content: flex-end;
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  .btn-danger-ghost {
    background: transparent;
    border: 1px solid rgba(239, 68, 68, 0.3);
    color: var(--red, #ef4444);
    cursor: pointer;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    transition: all 150ms var(--ease-smooth);
  }

  .btn-danger-ghost:hover {
    background: rgba(239, 68, 68, 0.1);
    border-color: rgba(239, 68, 68, 0.5);
  }

  .btn-sm {
    font-size: var(--text-xs);
    padding: 4px 10px;
  }

  /* ── Schedule Table Cells ────────────────────────────────────── */
  .schedule-name {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
  }

  .schedule-expr {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-secondary);
  }

  .last-run-cell {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .last-run-status {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: var(--radius-full);
  }

  .status-ok {
    background: rgba(16, 185, 129, 0.12);
    color: var(--green);
  }

  .status-error {
    background: rgba(239, 68, 68, 0.12);
    color: var(--red);
  }

  .status-muted {
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-tertiary);
  }

  .schedule-error-hint {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--red);
    opacity: 0.7;
    margin-top: 2px;
    cursor: help;
  }

  .schedule-actions {
    display: flex;
    gap: var(--space-1);
  }

  /* ── Form Toggle (reused from settings) ──────────────────────── */
  .form-toggle {
    width: 40px;
    height: 22px;
    border-radius: 11px;
    border: 1px solid var(--border-default);
    background: rgba(255, 255, 255, 0.06);
    cursor: pointer;
    position: relative;
    transition: all 200ms var(--ease-smooth);
    padding: 0;
  }

  .form-toggle::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-tertiary);
    transition: all 200ms var(--ease-smooth);
  }

  .form-toggle.active {
    background: rgba(131, 238, 213, 0.2);
    border-color: var(--cyan);
  }

  .form-toggle.active::after {
    left: 20px;
    background: var(--cyan);
  }

  /* ── Multi-Step Form ─────────────────────────────────────────── */
  .form-progress {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0;
    margin-bottom: var(--space-5);
    padding: var(--space-3) 0;
  }

  .form-progress-step {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 200ms var(--ease-smooth);
    flex-shrink: 0;
  }

  .form-progress-step.current {
    border-color: var(--cyan);
    background: rgba(131, 238, 213, 0.1);
    box-shadow: 0 0 12px rgba(131, 238, 213, 0.2);
  }

  .form-progress-step.completed {
    border-color: var(--green);
    background: rgba(16, 185, 129, 0.15);
  }

  .progress-step-num {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    color: var(--text-tertiary);
  }

  .form-progress-step.current .progress-step-num {
    color: var(--cyan);
  }

  .form-progress-step.completed .progress-step-num {
    color: var(--green);
  }

  .form-progress-line {
    width: 32px;
    height: 2px;
    background: var(--border-subtle);
    transition: background 200ms var(--ease-smooth);
  }

  .form-progress-line.filled {
    background: var(--green);
  }

  .form-step {
    min-height: 140px;
  }

  .form-nav {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-top: var(--space-4);
    margin-top: var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  /* ── Schedule Type Cards ─────────────────────────────────────── */
  .schedule-type-cards {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .sched-type-card {
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    text-align: center;
    transition: all 200ms var(--ease-smooth);
  }

  .sched-type-card:hover {
    border-color: rgba(131, 238, 213, 0.3);
  }

  .sched-type-card.active {
    border-color: var(--cyan);
    background: rgba(131, 238, 213, 0.06);
    color: var(--cyan);
  }

  .sched-type-title {
    display: block;
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    margin-bottom: 2px;
  }

  .sched-type-desc {
    display: block;
    font-size: var(--text-xs);
    opacity: 0.6;
  }

  /* ── Range Slider ────────────────────────────────────────────── */
  .slider-group {
    margin-top: var(--space-3);
  }

  .form-range {
    width: 100%;
    accent-color: var(--cyan);
    margin: var(--space-2) 0;
  }

  .range-labels {
    display: flex;
    justify-content: space-between;
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  /* ── Review Grid ─────────────────────────────────────────────── */
  .review-grid {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .review-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .review-row:last-child {
    border-bottom: none;
  }

  .review-key {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .review-val {
    font-size: var(--text-sm);
    color: var(--text-primary);
  }

  .review-val.mono {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .review-scope-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .tag-mini {
    font-size: 9px !important;
    padding: 1px 5px !important;
  }

  .tag-amber {
    background: rgba(245, 158, 11, 0.12);
    color: var(--amber);
    border: 1px solid rgba(245, 158, 11, 0.25);
  }
</style>
