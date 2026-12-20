<script lang="ts">
  import Camera from '@lucide/svelte/icons/camera';
  import { modal } from '$lib/utils/modal';
  import { onDestroy } from 'svelte';
  import {
    captureNamedSnapshot, listNamedSnapshots, getNamedSnapshot,
    deleteNamedSnapshot, compareSnapshots, exportNamedSnapshot
  } from '$lib/api/tauri';
  import type { NamedSnapshotSummary, NamedSnapshot, SnapshotComparison } from '$lib/types/ghost';

  // ── View Detail State ────────────────────────────────────────────
  let viewingSnapshot: NamedSnapshot | null = $state(null);
  let viewLoading: boolean = $state(false);

  // ── Capture Modal State ────────────────────────────────────────────
  let showCaptureModal: boolean = $state(false);
  let captureName: string = $state('');
  let captureDescription: string = $state('');
  let captureTagInput: string = $state('');
  let captureTags: string[] = $state([]);
  let includeSoftware: boolean = $state(true);
  let includeDrivers: boolean = $state(true);
  let includeServices: boolean = $state(true);
  let includeDevices: boolean = $state(true);
  let includeEvents: boolean = $state(false);
  let eventLogHours: number = $state(24);
  let isCapturing: boolean = $state(false);
  let captureError: string | null = $state(null);

  // ── Toast State ────────────────────────────────────────────────────
  let toastMessage: string | null = $state(null);
  let toastType: 'success' | 'error' = $state('success');
  let toastTimeout: ReturnType<typeof setTimeout> | null = null;

  // ── Snapshot Library State ─────────────────────────────────────────
  let snapshots: NamedSnapshotSummary[] = $state([]);
  let isLoading: boolean = $state(true);
  let searchQuery: string = $state('');
  let tagFilter: string = $state('');
  let sortColumn: 'name' | 'created_at' | 'health_score' | 'record_count' = $state('created_at');
  let sortDirection: 'asc' | 'desc' = $state('desc');
  let selectedIds: Set<string> = $state(new Set());

  // ── Comparison State ───────────────────────────────────────────────
  let compareA: string = $state('');
  let compareB: string = $state('');
  let comparison: SnapshotComparison | null = $state(null);
  let isComparing: boolean = $state(false);
  let compareError: string | null = $state(null);

  // ── Active Panel ───────────────────────────────────────────────────
  let activePanel: 'library' | 'compare' = $state('library');

  // ── Delete Confirmation ────────────────────────────────────────────
  let deleteTargets = $state<NamedSnapshotSummary[]>([]);
  let deleting = $state(false);

  // ── Derived ────────────────────────────────────────────────────────
  const allTags = $derived.by(() => {
    const tagSet = new Set<string>();
    for (const snap of snapshots) {
      for (const tag of snap.tags) {
        tagSet.add(tag);
      }
    }
    return [...tagSet].sort();
  });

  const filteredSnapshots = $derived.by(() => {
    let list = [...snapshots];

    // Tag filter
    if (tagFilter) {
      list = list.filter(s => s.tags.includes(tagFilter));
    }

    // Free-text search
    if (searchQuery.trim()) {
      const q = searchQuery.trim().toLowerCase();
      list = list.filter(s =>
        s.name.toLowerCase().includes(q) ||
        (s.description?.toLowerCase().includes(q) ?? false) ||
        s.tags.some(t => t.toLowerCase().includes(q))
      );
    }

    // Sort
    list.sort((a, b) => {
      let cmp = 0;
      switch (sortColumn) {
        case 'name':
          cmp = a.name.localeCompare(b.name);
          break;
        case 'created_at':
          cmp = a.created_at.localeCompare(b.created_at);
          break;
        case 'health_score':
          cmp = a.health_score - b.health_score;
          break;
        case 'record_count': {
          const countA = a.software_count + a.driver_count + a.service_count;
          const countB = b.software_count + b.driver_count + b.service_count;
          cmp = countA - countB;
          break;
        }
      }
      return sortDirection === 'asc' ? cmp : -cmp;
    });

    return list;
  });

  const selected = $derived(filteredSnapshots.filter(snap => selectedIds.has(snap.id)));
  const selectAll = $derived(selected.length > 0 && selected.length === filteredSnapshots.length);

  const canCompare = $derived(compareA !== '' && compareB !== '' && compareA !== compareB);

  // ── Load Snapshots on Mount ────────────────────────────────────────
  $effect(() => {
    loadSnapshots();
  });

  // ── Actions ────────────────────────────────────────────────────────
  async function loadSnapshots() {
    isLoading = true;
    try {
      snapshots = await listNamedSnapshots();
    } catch (e: any) {
      showToast(`Failed to load snapshots: ${e.message ?? e}`, 'error');
    } finally {
      isLoading = false;
    }
  }

  function openCaptureModal() {
    captureName = '';
    captureDescription = '';
    captureTagInput = '';
    captureTags = [];
    includeSoftware = true;
    includeDrivers = true;
    includeServices = true;
    includeDevices = true;
    includeEvents = false;
    eventLogHours = 24;
    captureError = null;
    showCaptureModal = true;
  }

  function closeCaptureModal() {
    if (!isCapturing) {
      showCaptureModal = false;
    }
  }

  function addTag() {
    const raw = captureTagInput.trim();
    if (!raw) return;
    const newTags = raw.split(',').map(t => t.trim()).filter(t => t.length > 0);
    for (const tag of newTags) {
      if (!captureTags.includes(tag)) {
        captureTags = [...captureTags, tag];
      }
    }
    captureTagInput = '';
  }

  function handleTagKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      addTag();
    }
  }

  function removeTag(tag: string) {
    captureTags = captureTags.filter(t => t !== tag);
  }

  async function handleCapture() {
    if (!captureName.trim()) {
      captureError = 'Snapshot name is required.';
      return;
    }
    if (includeEvents && (!Number.isInteger(eventLogHours) || eventLogHours < 1 || eventLogHours > 720)) {
      captureError = 'Enter a whole number from 1 to 720 hours.';
      return;
    }
    addTag();
    isCapturing = true;
    captureError = null;

    try {
      await captureNamedSnapshot(
        captureName.trim(),
        captureDescription.trim() || null,
        captureTags,
        includeSoftware,
        includeDrivers,
        includeServices,
        includeDevices,
        includeEvents,
        includeEvents ? eventLogHours : null
      );
      showCaptureModal = false;
      showToast(`Snapshot "${captureName.trim()}" captured successfully.`, 'success');
      await loadSnapshots();
    } catch (e: any) {
      captureError = e.message ?? String(e);
    } finally {
      isCapturing = false;
    }
  }

  onDestroy(() => {
    if (toastTimeout) clearTimeout(toastTimeout);
  });

  function showToast(msg: string, type: 'success' | 'error') {
    toastMessage = msg;
    toastType = type;
    if (toastTimeout) clearTimeout(toastTimeout);
    toastTimeout = setTimeout(() => {
      toastMessage = null;
    }, 5000);
  }

  function toggleSort(col: typeof sortColumn) {
    if (sortColumn === col) {
      sortDirection = sortDirection === 'asc' ? 'desc' : 'asc';
    } else {
      sortColumn = col;
      sortDirection = col === 'created_at' ? 'desc' : 'asc';
    }
  }

  function sortArrow(col: typeof sortColumn): string {
    if (sortColumn !== col) return '';
    return sortDirection === 'asc' ? ' \u25B2' : ' \u25BC';
  }

  function toggleSelectAll() {
    selectedIds = selectAll ? new Set() : new Set(filteredSnapshots.map(s => s.id));
  }

  function toggleSelect(id: string) {
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedIds = next;
  }

  function closeDelete() {
    if (!deleting) deleteTargets = [];
  }

  async function executeDelete() {
    if (deleting || !deleteTargets.length) return;
    deleting = true;
    const removed = new Set<string>();
    try {
      for (const snap of deleteTargets) {
        await deleteNamedSnapshot(snap.id);
        removed.add(snap.id);
      }
      showToast(removed.size === 1 ? 'Snapshot deleted.' : `${removed.size} snapshots deleted.`, 'success');
    } catch (error) {
      showToast(`Deleted ${removed.size} of ${deleteTargets.length}. ${String(error)}`, 'error');
    } finally {
      selectedIds = new Set([...selectedIds].filter(id => !removed.has(id)));
      if (viewingSnapshot && removed.has(viewingSnapshot.id)) viewingSnapshot = null;
      if (removed.has(compareA)) compareA = '';
      if (removed.has(compareB)) compareB = '';
      if (!canCompare) comparison = null;
      deleting = false;
      deleteTargets = [];
      await loadSnapshots();
    }
  }

  async function handleExport(id: string, format: string) {
    try {
      const path = await exportNamedSnapshot(id, format);
      showToast(`Exported to: ${path}`, 'success');
    } catch (e: any) {
      showToast(`Export failed: ${e.message ?? e}`, 'error');
    }
  }

  async function handleView(id: string) {
    viewLoading = true;
    viewingSnapshot = null;
    try {
      viewingSnapshot = await getNamedSnapshot(id);
    } catch (e: any) {
      showToast(`Failed to load snapshot: ${e.message ?? e}`, 'error');
    } finally {
      viewLoading = false;
    }
  }

  async function runComparison() {
    if (!canCompare) return;
    isComparing = true;
    compareError = null;
    comparison = null;
    try {
      const a = compareA, b = compareB;
      const result = await compareSnapshots(a, b);
      if (a === compareA && b === compareB) comparison = result;
    } catch (e: any) {
      compareError = e.message ?? String(e);
    } finally {
      isComparing = false;
    }
  }

  // ── Utility Functions ──────────────────────────────────────────────
  function healthGrade(score: number): string {
    if (score >= 90) return 'A';
    if (score >= 75) return 'B';
    if (score >= 60) return 'C';
    if (score >= 40) return 'D';
    return 'F';
  }

  function healthGradeClass(score: number): string {
    const grade = healthGrade(score);
    switch (grade) {
      case 'A': return 'grade-a';
      case 'B': return 'grade-b';
      case 'C': return 'grade-c';
      case 'D': return 'grade-d';
      case 'F': return 'grade-f';
      default: return '';
    }
  }

  function tagColor(tag: string): string {
    const colors = ['tag-cyan', 'tag-violet', 'tag-green', 'tag-amber', 'tag-blue', 'tag-red'];
    let hash = 0;
    for (let i = 0; i < tag.length; i++) {
      hash = tag.charCodeAt(i) + ((hash << 5) - hash);
    }
    return colors[Math.abs(hash) % colors.length];
  }

  function recordCount(s: NamedSnapshotSummary): number {
    return s.software_count + s.driver_count + s.service_count;
  }

  function formatTimestamp(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit', hour12: false,
    });
  }

  function formatDelta(value: number): string {
    const sign = value >= 0 ? '+' : '';
    return `${sign}${value.toFixed(1)}`;
  }

  function deltaClass(value: number, invertColors: boolean = false): string {
    if (Math.abs(value) < 0.5) return 'delta-neutral';
    if (invertColors) {
      return value > 0 ? 'delta-negative' : 'delta-positive';
    }
    return value > 0 ? 'delta-positive' : 'delta-negative';
  }

  function snapshotName(id: string): string {
    const snap = snapshots.find(s => s.id === id);
    return snap?.name ?? id.slice(0, 8);
  }
</script>

<div class="page-snapshots">
  <!-- Header with Capture Button -->
  <div class="snap-header animate-in" style="animation-delay: 0ms;">
    <div>
      <p class="view-subtitle">Capture, compare, and track system state over time</p>
    </div>
    <button class="btn btn-primary capture-hero-btn" onclick={openCaptureModal}>
      <Camera size={17} />
      Capture Snapshot
    </button>
  </div>

  <!-- Panel Tabs -->
  <div class="panel-tabs animate-in" style="animation-delay: 60ms;">
    <div class="segmented-control">
      <button
        class="segmented-btn"
        class:active={activePanel === 'library'}
        aria-pressed={activePanel === 'library'}
        onclick={() => activePanel = 'library'}
      >
        Library
      </button>
      <button
        class="segmented-btn"
        class:active={activePanel === 'compare'}
        aria-pressed={activePanel === 'compare'}
        onclick={() => activePanel = 'compare'}
      >
        Compare
      </button>
    </div>
  </div>

  <!-- ═══════════════════ SNAPSHOT LIBRARY ═══════════════════ -->
  {#if activePanel === 'library'}
    <div class="glass-panel animate-in" style="animation-delay: 120ms;">
      <div class="panel-header">
        <span class="panel-title">
          Snapshot Library
          <span class="count-badge">{snapshots.length}</span>
        </span>
      </div>

      <!-- Filters Row -->
      <div class="filters-row">
        <div class="filter-group">
          <input
            type="text"
            class="form-input search-input"
            placeholder="Search snapshots..."
            aria-label="Search snapshots"
            oninput={() => selectedIds = new Set()}
            bind:value={searchQuery}
          />
        </div>
        <div class="filter-group">
          <select
            class="form-select"
            aria-label="Filter by tag"
            onchange={() => selectedIds = new Set()}
            bind:value={tagFilter}
          >
            <option value="">All Tags</option>
            {#each allTags as tag}
              <option value={tag}>{tag}</option>
            {/each}
          </select>
        </div>

        {#if selected.length}
          <div class="bulk-actions">
            <span class="bulk-count">{selected.length} selected</span>
            <button class="btn btn-danger bulk-delete-btn" onclick={() => deleteTargets = [...selected]}>
              Delete Selected
            </button>
          </div>
        {/if}
      </div>

      <!-- Table -->
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th style="width: 36px;">
                <input
                  type="checkbox"
                  checked={selectAll}
                  indeterminate={selected.length > 0 && !selectAll}
                  disabled={!filteredSnapshots.length || isLoading}
                  onchange={toggleSelectAll}
                  aria-label="Select all visible snapshots"
                />
              </th>
              <th class:sorted={sortColumn === 'name'} aria-sort={sortColumn === 'name' ? (sortDirection === 'asc' ? 'ascending' : 'descending') : undefined}>
                <button class="sort-button" onclick={() => toggleSort('name')}>Name<span class="sort-arrow">{sortArrow('name')}</span></button>
              </th>
              <th class:sorted={sortColumn === 'created_at'} aria-sort={sortColumn === 'created_at' ? (sortDirection === 'asc' ? 'ascending' : 'descending') : undefined}>
                <button class="sort-button" onclick={() => toggleSort('created_at')}>Date<span class="sort-arrow">{sortArrow('created_at')}</span></button>
              </th>
              <th>Tags</th>
              <th class:sorted={sortColumn === 'health_score'} aria-sort={sortColumn === 'health_score' ? (sortDirection === 'asc' ? 'ascending' : 'descending') : undefined}>
                <button class="sort-button" onclick={() => toggleSort('health_score')}>Health<span class="sort-arrow">{sortArrow('health_score')}</span></button>
              </th>
              <th class:sorted={sortColumn === 'record_count'} aria-sort={sortColumn === 'record_count' ? (sortDirection === 'asc' ? 'ascending' : 'descending') : undefined}>
                <button class="sort-button" onclick={() => toggleSort('record_count')}>Records<span class="sort-arrow">{sortArrow('record_count')}</span></button>
              </th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {#if isLoading}
              <tr>
                <td colspan="7" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                  <span class="spinner"></span>
                  Loading snapshots...
                </td>
              </tr>
            {:else if filteredSnapshots.length > 0}
              {#each filteredSnapshots as snap, i}
                <tr class="animate-in" style="animation-delay: {180 + i * 30}ms;">
                  <td>
                    <input
                      type="checkbox"
                      checked={selectedIds.has(snap.id)}
                      onchange={() => toggleSelect(snap.id)}
                      aria-label="Select {snap.name}"
                    />
                  </td>
                  <td>
                    <div class="snap-name-cell">
                      <span class="snap-name">{snap.name}</span>
                      {#if snap.description}
                        <span class="snap-desc" title={snap.description}>{snap.description}</span>
                      {/if}
                    </div>
                  </td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">
                    {formatTimestamp(snap.created_at)}
                  </td>
                  <td>
                    <div class="tag-list">
                      {#each snap.tags as tag}
                        <span class="tag {tagColor(tag)}">{tag}</span>
                      {/each}
                    </div>
                  </td>
                  <td>
                    <div class="health-cell">
                      <span class="health-grade {healthGradeClass(snap.health_score)}">
                        {healthGrade(snap.health_score)}
                      </span>
                      <span class="health-value">{snap.health_score}</span>
                    </div>
                  </td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">
                    {recordCount(snap).toLocaleString()}
                  </td>
                  <td>
                    <div class="action-btns">
                      <button
                        class="btn action-btn"
                        title="View snapshot details"
                        onclick={() => handleView(snap.id)}
                      >
                        View
                      </button>
                      <button
                        class="btn action-btn"
                        title="Use in comparison"
                        onclick={() => { compareA = snap.id; comparison = null; compareError = null; activePanel = 'compare'; }}
                      >
                        Diff
                      </button>
                      <button
                        class="btn action-btn"
                        title="Export as JSON"
                        onclick={() => handleExport(snap.id, 'json')}
                      >
                        Export
                      </button>
                      <button
                        class="btn btn-danger action-btn"
                        title="Delete snapshot"
                        onclick={() => deleteTargets = [snap]}
                      >
                        Delete
                      </button>
                    </div>
                  </td>
                </tr>
              {/each}
            {:else}
              <tr>
                <td colspan="7" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                  {#if searchQuery || tagFilter}
                    No snapshots match your filters.
                  {:else}
                    No snapshots yet. Capture your first snapshot above.
                  {/if}
                </td>
              </tr>
            {/if}
          </tbody>
        </table>
      </div>
    </div>

    <!-- ═══════════════════ SNAPSHOT DETAIL PANEL ═══════════════════ -->
    {#if viewLoading}
      <div class="glass-panel animate-in" style="animation-delay: 140ms;">
        <div class="panel-body" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
          <span class="spinner"></span>
          Loading snapshot details...
        </div>
      </div>
    {:else if viewingSnapshot}
      <div class="glass-panel animate-in" style="animation-delay: 140ms;">
        <div class="panel-header">
          <span class="panel-title">
            Snapshot Detail
          </span>
          <button class="btn" onclick={() => viewingSnapshot = null}>Close</button>
        </div>
        <div class="panel-body">
          <div class="view-detail-grid">
            <div class="view-detail-item">
              <span class="view-detail-label">Name</span>
              <span class="view-detail-value">{viewingSnapshot.name}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Description</span>
              <span class="view-detail-value">{viewingSnapshot.description ?? '\u2014'}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Created</span>
              <span class="view-detail-value" style="font-family: var(--font-mono); font-size: var(--text-xs);">
                {formatTimestamp(viewingSnapshot.created_at)}
              </span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Created By</span>
              <span class="view-detail-value">{viewingSnapshot.created_by}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Tags</span>
              <span class="view-detail-value">
                {#if viewingSnapshot.tags.length > 0}
                  <span class="tag-list">
                    {#each viewingSnapshot.tags as tag}
                      <span class="tag {tagColor(tag)}">{tag}</span>
                    {/each}
                  </span>
                {:else}
                  <span style="color: var(--text-tertiary);">&mdash;</span>
                {/if}
              </span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Health Score</span>
              <span class="view-detail-value">
                <span class="health-grade {healthGradeClass(viewingSnapshot.health_score.overall)}">
                  {healthGrade(viewingSnapshot.health_score.overall)}
                </span>
                <span class="health-value" style="margin-left: var(--space-2);">
                  {viewingSnapshot.health_score.overall}
                </span>
              </span>
            </div>
          </div>

          <div class="view-detail-divider"></div>

          <div class="view-detail-grid">
            <div class="view-detail-item">
              <span class="view-detail-label">Software</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.installed_software.length}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Drivers</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.loaded_drivers.length}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Services</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.system_services.length}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">Startup Entries</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.startup_entries.length}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">USB Devices</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.usb_devices.length}</span>
            </div>
            <div class="view-detail-item">
              <span class="view-detail-label">System Events</span>
              <span class="view-detail-value" style="font-family: var(--font-mono);">{viewingSnapshot.recent_system_events.length}</span>
            </div>
          </div>
        </div>
      </div>
    {/if}

  <!-- ═══════════════════ COMPARISON VIEW ═══════════════════ -->
  {:else if activePanel === 'compare'}
    <div class="glass-panel animate-in" style="animation-delay: 120ms;">
      <div class="panel-header">
        <span class="panel-title">Snapshot Comparison</span>
      </div>
      <div class="panel-body">
        <div class="compare-selectors">
          <div class="compare-selector">
            <label class="form-label" for="compare-a">Baseline (A)</label>
            <select id="compare-a" class="form-select" bind:value={compareA} disabled={isComparing} onchange={() => { comparison = null; compareError = null; }}>
              <option value="">Select snapshot...</option>
              {#each snapshots as snap}
                <option value={snap.id}>{snap.name} ({formatTimestamp(snap.created_at)})</option>
              {/each}
            </select>
          </div>
          <div class="compare-vs">VS</div>
          <div class="compare-selector">
            <label class="form-label" for="compare-b">Target (B)</label>
            <select id="compare-b" class="form-select" bind:value={compareB} disabled={isComparing} onchange={() => { comparison = null; compareError = null; }}>
              <option value="">Select snapshot...</option>
              {#each snapshots as snap}
                <option value={snap.id}>{snap.name} ({formatTimestamp(snap.created_at)})</option>
              {/each}
            </select>
          </div>
          <button
            class="btn btn-primary compare-run-btn"
            onclick={runComparison}
            disabled={!canCompare || isComparing}
          >
            {#if isComparing}
              <span class="spinner"></span>
              Comparing...
            {:else}
              Compare
            {/if}
          </button>
        </div>

        {#if compareError}
          <div class="error-toast animate-in" style="margin-top: var(--space-3);">
            <span class="error-text">{compareError}</span>
          </div>
        {/if}
      </div>
    </div>

    <!-- Comparison Results -->
    {#if comparison}
      <!-- Health Delta -->
      <div class="glass-panel animate-in" style="animation-delay: 180ms;">
        <div class="panel-header">
          <span class="panel-title">Health Score Delta</span>
        </div>
        <div class="panel-body">
          <div class="health-delta-display">
            <div class="health-delta-card">
              <span class="health-delta-label">Baseline (A)</span>
              <span class="health-delta-name">{snapshotName(comparison.snapshot_a)}</span>
              <span class="health-delta-date">{formatTimestamp(comparison.timestamp_a)}</span>
            </div>
            <div class="health-delta-arrow">
              <span class="delta-big {deltaClass(comparison.health_delta)}">
                {formatDelta(comparison.health_delta)}
              </span>
            </div>
            <div class="health-delta-card">
              <span class="health-delta-label">Target (B)</span>
              <span class="health-delta-name">{snapshotName(comparison.snapshot_b)}</span>
              <span class="health-delta-date">{formatTimestamp(comparison.timestamp_b)}</span>
            </div>
          </div>
        </div>
      </div>

      <!-- Metric Deltas -->
      <div class="glass-panel animate-in" style="animation-delay: 240ms;">
        <div class="panel-header">
          <span class="panel-title">Metric Deltas</span>
        </div>
        <div class="panel-body">
          <div class="metric-delta-grid">
            <div class="metric-delta-item">
              <span class="metric-delta-label">CPU Usage</span>
              <span class="metric-delta-value {deltaClass(comparison.metric_deltas.cpu_usage_delta, true)}">
                {formatDelta(comparison.metric_deltas.cpu_usage_delta)}%
              </span>
            </div>
            <div class="metric-delta-item">
              <span class="metric-delta-label">CPU Temp</span>
              <span class="metric-delta-value {deltaClass(comparison.metric_deltas.cpu_temp_delta, true)}">
                {formatDelta(comparison.metric_deltas.cpu_temp_delta)}&deg;C
              </span>
            </div>
            <div class="metric-delta-item">
              <span class="metric-delta-label">GPU Usage</span>
              <span class="metric-delta-value {deltaClass(comparison.metric_deltas.gpu_usage_delta, true)}">
                {formatDelta(comparison.metric_deltas.gpu_usage_delta)}%
              </span>
            </div>
            <div class="metric-delta-item">
              <span class="metric-delta-label">GPU Temp</span>
              <span class="metric-delta-value {deltaClass(comparison.metric_deltas.gpu_temp_delta, true)}">
                {formatDelta(comparison.metric_deltas.gpu_temp_delta)}&deg;C
              </span>
            </div>
            <div class="metric-delta-item">
              <span class="metric-delta-label">Memory Usage</span>
              <span class="metric-delta-value {deltaClass(comparison.metric_deltas.memory_usage_delta, true)}">
                {formatDelta(comparison.metric_deltas.memory_usage_delta)}%
              </span>
            </div>
            {#each comparison.metric_deltas.disk_usage_deltas as [diskName, delta]}
              <div class="metric-delta-item">
                <span class="metric-delta-label">Disk: {diskName}</span>
                <span class="metric-delta-value {deltaClass(delta, true)}">
                  {formatDelta(delta)}%
                </span>
              </div>
            {/each}
          </div>

          {#if comparison.metric_deltas.benchmark_score_deltas}
            <div class="bench-deltas">
              <h4 class="subsection-title">Benchmark Score Deltas</h4>
              <div class="metric-delta-grid">
                {#if comparison.metric_deltas.benchmark_score_deltas.cpu_integer_delta_percent !== null}
                  <div class="metric-delta-item">
                    <span class="metric-delta-label">CPU Integer</span>
                    <span class="metric-delta-value {deltaClass(comparison.metric_deltas.benchmark_score_deltas.cpu_integer_delta_percent)}">
                      {formatDelta(comparison.metric_deltas.benchmark_score_deltas.cpu_integer_delta_percent)}%
                    </span>
                  </div>
                {/if}
                {#if comparison.metric_deltas.benchmark_score_deltas.cpu_float_delta_percent !== null}
                  <div class="metric-delta-item">
                    <span class="metric-delta-label">CPU Float</span>
                    <span class="metric-delta-value {deltaClass(comparison.metric_deltas.benchmark_score_deltas.cpu_float_delta_percent)}">
                      {formatDelta(comparison.metric_deltas.benchmark_score_deltas.cpu_float_delta_percent)}%
                    </span>
                  </div>
                {/if}
                {#if comparison.metric_deltas.benchmark_score_deltas.memory_read_delta_percent !== null}
                  <div class="metric-delta-item">
                    <span class="metric-delta-label">Memory Read</span>
                    <span class="metric-delta-value {deltaClass(comparison.metric_deltas.benchmark_score_deltas.memory_read_delta_percent)}">
                      {formatDelta(comparison.metric_deltas.benchmark_score_deltas.memory_read_delta_percent)}%
                    </span>
                  </div>
                {/if}
                {#if comparison.metric_deltas.benchmark_score_deltas.memory_write_delta_percent !== null}
                  <div class="metric-delta-item">
                    <span class="metric-delta-label">Memory Write</span>
                    <span class="metric-delta-value {deltaClass(comparison.metric_deltas.benchmark_score_deltas.memory_write_delta_percent)}">
                      {formatDelta(comparison.metric_deltas.benchmark_score_deltas.memory_write_delta_percent)}%
                    </span>
                  </div>
                {/if}
                {#if comparison.metric_deltas.benchmark_score_deltas.memory_copy_delta_percent !== null}
                  <div class="metric-delta-item">
                    <span class="metric-delta-label">Memory Copy</span>
                    <span class="metric-delta-value {deltaClass(comparison.metric_deltas.benchmark_score_deltas.memory_copy_delta_percent)}">
                      {formatDelta(comparison.metric_deltas.benchmark_score_deltas.memory_copy_delta_percent)}%
                    </span>
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      </div>

      <!-- Hardware Changes -->
      {#if comparison.hardware_changes.length > 0}
        <div class="glass-panel animate-in" style="animation-delay: 300ms;">
          <div class="panel-header">
            <span class="panel-title">
              Hardware Changes
              <span class="count-badge">{comparison.hardware_changes.length}</span>
            </span>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Category</th>
                  <th>Field</th>
                  <th>Old Value</th>
                  <th>New Value</th>
                  <th>Type</th>
                </tr>
              </thead>
              <tbody>
                {#each comparison.hardware_changes as change, i}
                  <tr class="animate-in" style="animation-delay: {340 + i * 25}ms;">
                    <td>{change.category}</td>
                    <td>{change.field}</td>
                    <td class="val-old">{change.previous_value || '\u2014'}</td>
                    <td class="val-new">{change.current_value || '\u2014'}</td>
                    <td>
                      <span class="tag {change.change_type === 'Added' ? 'tag-green' : change.change_type === 'Removed' ? 'tag-red' : 'tag-amber'}">
                        {change.change_type}
                      </span>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {/if}

      <!-- Software Changes -->
      {#if comparison.software_changes.added.length > 0 || comparison.software_changes.removed.length > 0 || comparison.software_changes.updated.length > 0}
        <div class="glass-panel animate-in" style="animation-delay: 360ms;">
          <div class="panel-header">
            <span class="panel-title">
              Software Changes
              <span class="count-badge">
                {comparison.software_changes.added.length + comparison.software_changes.removed.length + comparison.software_changes.updated.length}
              </span>
            </span>
          </div>
          <div class="panel-body">
            {#if comparison.software_changes.added.length > 0}
              <div class="change-section">
                <h4 class="change-section-title change-added">Added ({comparison.software_changes.added.length})</h4>
                <div class="change-list">
                  {#each comparison.software_changes.added as sw}
                    <div class="change-item added">
                      <span class="change-name">{sw.name}</span>
                      <span class="change-detail">{sw.version ?? ''}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            {#if comparison.software_changes.removed.length > 0}
              <div class="change-section">
                <h4 class="change-section-title change-removed">Removed ({comparison.software_changes.removed.length})</h4>
                <div class="change-list">
                  {#each comparison.software_changes.removed as sw}
                    <div class="change-item removed">
                      <span class="change-name">{sw.name}</span>
                      <span class="change-detail">{sw.version ?? ''}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            {#if comparison.software_changes.updated.length > 0}
              <div class="change-section">
                <h4 class="change-section-title change-updated">Updated ({comparison.software_changes.updated.length})</h4>
                <div class="table-wrap">
                  <table class="data-table">
                    <thead>
                      <tr>
                        <th>Name</th>
                        <th>Old Version</th>
                        <th>New Version</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each comparison.software_changes.updated as sw}
                        <tr>
                          <td>{sw.name}</td>
                          <td class="val-old">{sw.old_version}</td>
                          <td class="val-new">{sw.new_version}</td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Driver Changes -->
      {#if comparison.driver_changes.length > 0}
        <div class="glass-panel animate-in" style="animation-delay: 420ms;">
          <div class="panel-header">
            <span class="panel-title">
              Driver Changes
              <span class="count-badge">{comparison.driver_changes.length}</span>
            </span>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Driver</th>
                  <th>Field</th>
                  <th>Old Value</th>
                  <th>New Value</th>
                  <th>Type</th>
                </tr>
              </thead>
              <tbody>
                {#each comparison.driver_changes as change}
                  <tr>
                    <td>{change.name}</td>
                    <td>{change.field}</td>
                    <td class="val-old">{change.previous_value || '\u2014'}</td>
                    <td class="val-new">{change.current_value || '\u2014'}</td>
                    <td>
                      <span class="tag {change.change_type === 'Added' ? 'tag-green' : change.change_type === 'Removed' ? 'tag-red' : 'tag-amber'}">
                        {change.change_type}
                      </span>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {/if}

      <!-- Service Changes -->
      {#if comparison.service_changes.length > 0}
        <div class="glass-panel animate-in" style="animation-delay: 480ms;">
          <div class="panel-header">
            <span class="panel-title">
              Service Changes
              <span class="count-badge">{comparison.service_changes.length}</span>
            </span>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Service</th>
                  <th>Field</th>
                  <th>Old Value</th>
                  <th>New Value</th>
                  <th>Type</th>
                </tr>
              </thead>
              <tbody>
                {#each comparison.service_changes as change}
                  <tr>
                    <td>{change.name}</td>
                    <td>{change.field}</td>
                    <td class="val-old">{change.previous_value || '\u2014'}</td>
                    <td class="val-new">{change.current_value || '\u2014'}</td>
                    <td>
                      <span class="tag {change.change_type === 'Added' ? 'tag-green' : change.change_type === 'Removed' ? 'tag-red' : 'tag-amber'}">
                        {change.change_type}
                      </span>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {/if}

      <!-- No Changes Summary -->
      {#if comparison.hardware_changes.length === 0 && comparison.software_changes.added.length === 0 && comparison.software_changes.removed.length === 0 && comparison.software_changes.updated.length === 0 && comparison.driver_changes.length === 0 && comparison.service_changes.length === 0}
        <div class="glass-panel animate-in" style="animation-delay: 300ms;">
          <div class="panel-body" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
            No hardware, software, driver, or service changes detected between these snapshots.
          </div>
        </div>
      {/if}
    {/if}
  {/if}
</div>

<!-- ═══════════════════ CAPTURE MODAL ═══════════════════ -->
{#if showCaptureModal}
  <dialog class="modal modal-md" use:modal={closeCaptureModal} aria-labelledby="capture-snapshot-title">
    <div class="modal-header">
      <span id="capture-snapshot-title" class="modal-title">Capture Snapshot</span>
      <button class="btn btn-ghost modal-close" disabled={isCapturing} onclick={closeCaptureModal} aria-label="Close">&times;</button>
    </div>
    <div class="modal-body">
      <!-- Name -->
      <div class="form-group">
        <label class="form-label" for="snap-name">Snapshot Name *</label>
        <input
          id="snap-name"
          type="text"
          class="form-input"
          bind:value={captureName}
          placeholder="e.g. Pre-Update Baseline"
          disabled={isCapturing}
        />
      </div>

      <!-- Description -->
      <div class="form-group">
        <label class="form-label" for="snap-desc">Description (optional)</label>
        <textarea
          id="snap-desc"
          class="form-input form-textarea"
          bind:value={captureDescription}
          placeholder="Notes about this snapshot..."
          rows="3"
          disabled={isCapturing}
        ></textarea>
      </div>

      <!-- Tags -->
      <div class="form-group">
        <label class="form-label" for="snap-tags">Tags (comma-separated)</label>
        <div class="tag-input-wrap">
          <div class="tag-chips">
            {#each captureTags as tag}
              <span class="tag tag-cyan tag-removable">
                {tag}
                <button class="tag-remove" onclick={() => removeTag(tag)} aria-label="Remove tag {tag}">&times;</button>
              </span>
            {/each}
          </div>
          <input
            id="snap-tags"
            type="text"
            class="form-input"
            bind:value={captureTagInput}
            placeholder="Type tag, press Enter or comma..."
            onkeydown={handleTagKeydown}
            onblur={addTag}
            disabled={isCapturing}
          />
        </div>
      </div>

      <!-- Inventory Toggles -->
      <div class="form-group">
        <span id="inventory-options" class="form-label">Extended Inventory</span>
        <div class="toggle-grid" role="group" aria-labelledby="inventory-options">
          <label class="toggle-item">
            <button
              class="form-toggle"
              class:active={includeSoftware}
              onclick={() => includeSoftware = !includeSoftware}
              disabled={isCapturing}
              aria-checked={includeSoftware}
              aria-label="Software"
              role="switch"
            ></button>
            <span class="toggle-label">Software</span>
          </label>
          <label class="toggle-item">
            <button
              class="form-toggle"
              class:active={includeDrivers}
              onclick={() => includeDrivers = !includeDrivers}
              disabled={isCapturing}
              aria-checked={includeDrivers}
              aria-label="Drivers"
              role="switch"
            ></button>
            <span class="toggle-label">Drivers</span>
          </label>
          <label class="toggle-item">
            <button
              class="form-toggle"
              class:active={includeServices}
              onclick={() => includeServices = !includeServices}
              disabled={isCapturing}
              aria-checked={includeServices}
              aria-label="Services"
              role="switch"
            ></button>
            <span class="toggle-label">Services</span>
          </label>
          <label class="toggle-item">
            <button
              class="form-toggle"
              class:active={includeDevices}
              onclick={() => includeDevices = !includeDevices}
              disabled={isCapturing}
              aria-checked={includeDevices}
              aria-label="Devices"
              role="switch"
            ></button>
            <span class="toggle-label">Devices</span>
          </label>
          <label class="toggle-item">
            <button
              class="form-toggle"
              class:active={includeEvents}
              onclick={() => includeEvents = !includeEvents}
              disabled={isCapturing}
              aria-checked={includeEvents}
              aria-label="Events"
              role="switch"
            ></button>
            <span class="toggle-label">Events</span>
          </label>
        </div>
      </div>

      <!-- Event Log Hours (conditional) -->
      {#if includeEvents}
        <div class="form-group animate-in">
          <label class="form-label" for="event-hours">Event Log Hours</label>
          <input
            id="event-hours"
            type="number"
            class="form-input"
            bind:value={eventLogHours}
            min="1"
            max="720"
            disabled={isCapturing}
            style="max-width: 120px;"
          />
          <span class="form-hint">Hours of event history to capture (1-720)</span>
        </div>
      {/if}

      <!-- Capture Error -->
      {#if captureError}
        <div class="error-toast animate-in" role="alert">
          <span class="error-text">{captureError}</span>
        </div>
      {/if}

      <!-- Progress during capture -->
      {#if isCapturing}
        <div class="capture-progress animate-in">
          <div class="progress-bar">
            <div class="progress-bar-fill shimmer" style="width: 100%;"></div>
          </div>
          <span class="capture-progress-text">Capturing system state...</span>
        </div>
      {/if}
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={closeCaptureModal} disabled={isCapturing}>Cancel</button>
      <button class="btn btn-primary" onclick={handleCapture} disabled={isCapturing || !captureName.trim()}>
        {#if isCapturing}
          <span class="spinner"></span>
          Capturing...
        {:else}
          Capture
        {/if}
      </button>
    </div>
  </dialog>
{/if}

<!-- ═══════════════════ DELETE CONFIRMATION MODAL ═══════════════════ -->
{#if deleteTargets.length}
  <dialog class="modal modal-sm" use:modal={closeDelete} aria-labelledby="confirm-delete-title">
    <div class="modal-header">
      <span id="confirm-delete-title" class="modal-title">Confirm Delete</span>
    </div>
    <div class="modal-body">
      <p style="color: var(--text-secondary); font-size: var(--text-sm);">
        Permanently delete {deleteTargets.length === 1 ? 'this snapshot' : `these ${deleteTargets.length} snapshots`}? This action cannot be undone.
      </p>
      <ul class="delete-targets">
        {#each deleteTargets as snap}
          <li>{snap.name} · {formatTimestamp(snap.created_at)}</li>
        {/each}
      </ul>
    </div>
    <div class="modal-footer">
      <button class="btn" onclick={closeDelete} disabled={deleting}>Cancel</button>
      <button class="btn btn-danger" onclick={executeDelete} disabled={deleting}>{deleting ? 'Deleting…' : 'Delete'}</button>
    </div>
  </dialog>
{/if}

<!-- ═══════════════════ TOAST NOTIFICATION ═══════════════════ -->
{#if toastMessage}
  <div class="toast-container" role="status">
    <div class="toast {toastType} animate-in">
      <div style="display: flex; align-items: center; gap: var(--space-2);">
        {#if toastType === 'success'}
          <span class="toast-icon" style="color: var(--green);">&#10003;</span>
        {:else}
          <span class="toast-icon" style="color: var(--red);">&#10007;</span>
        {/if}
        <span style="font-size: var(--text-sm); color: var(--text-primary);">{toastMessage}</span>
      </div>
      <button
        class="toast-dismiss"
        onclick={() => toastMessage = null}
        aria-label="Dismiss notification"
      >&times;</button>
    </div>
  </div>
{/if}

<style>
  .page-snapshots {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  /* ── Header ─────────────────────────────────────────────────────── */
  .snap-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .sort-button {
    border: none;
    background: none;
    font: inherit;
    color: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
  }
  .delete-targets {
    padding: var(--space-3) 0 0 var(--space-4);
    overflow-wrap: anywhere;
    overflow-y: auto;
    max-height: 30vh;
  }

  .view-subtitle {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-top: var(--space-1);
  }

  .capture-hero-btn {
    padding: var(--space-3) var(--space-5);
    font-size: var(--text-md);
    gap: var(--space-2);
  }

  /* ── Panel Tabs ─────────────────────────────────────────────────── */
  .panel-tabs {
    display: flex;
    align-items: center;
  }

  /* ── Filters ────────────────────────────────────────────────────── */
  .filters-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .filter-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .search-input {
    width: 260px;
  }

  .bulk-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-left: auto;
  }

  .bulk-count {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .bulk-delete-btn {
    font-size: var(--text-xs);
    padding: 4px 10px;
  }

  /* ── Table ──────────────────────────────────────────────────────── */
  .table-wrap {
    overflow-x: auto;
    overflow-y: auto;
    max-height: 520px;
  }

  .snap-name-cell {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .snap-name {
    font-weight: 600;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .snap-desc {
    font-size: 10px;
    color: var(--text-tertiary);
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  /* ── Health Cell ────────────────────────────────────────────────── */
  .health-cell {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .health-grade {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    font-family: var(--font-display);
    font-size: var(--text-md);
    font-weight: 800;
  }

  .grade-a {
    background: rgba(16, 185, 129, 0.15);
    color: var(--green);
  }

  .grade-b {
    background: rgba(131, 238, 213, 0.12);
    color: var(--cyan);
  }

  .grade-c {
    background: rgba(245, 158, 11, 0.15);
    color: var(--amber);
  }

  .grade-d {
    background: rgba(239, 68, 68, 0.12);
    color: var(--red);
  }

  .grade-f {
    background: rgba(239, 68, 68, 0.2);
    color: var(--red);
  }

  .health-value {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  /* ── Action Buttons ─────────────────────────────────────────────── */
  .action-btns {
    display: flex;
    gap: 4px;
  }

  .action-btn {
    padding: 2px 8px;
    font-size: 10px;
    white-space: nowrap;
  }

  /* ── Comparison Selectors ───────────────────────────────────────── */
  .compare-selectors {
    display: flex;
    align-items: flex-end;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .compare-selector {
    flex: 1;
    min-width: 200px;
  }

  .compare-selector .form-select {
    width: 100%;
  }

  .compare-vs {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 800;
    color: var(--violet);
    padding-bottom: var(--space-2);
    flex-shrink: 0;
  }

  .compare-run-btn {
    min-width: 120px;
    justify-content: center;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  /* ── Health Delta Display ───────────────────────────────────────── */
  .health-delta-display {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-6);
    padding: var(--space-4) 0;
  }

  .health-delta-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-4);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    min-width: 180px;
  }

  .health-delta-label {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .health-delta-name {
    font-family: var(--font-display);
    font-size: var(--text-md);
    font-weight: 700;
    color: var(--text-primary);
  }

  .health-delta-date {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .health-delta-arrow {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
  }

  .delta-big {
    font-family: var(--font-display);
    font-size: var(--text-2xl);
    font-weight: 900;
  }

  /* ── Metric Deltas Grid ─────────────────────────────────────────── */
  .metric-delta-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-3);
  }

  .metric-delta-item {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .metric-delta-label {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .metric-delta-value {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 700;
  }

  .delta-positive {
    color: var(--green);
  }

  .delta-negative {
    color: var(--red);
  }

  .delta-neutral {
    color: var(--text-tertiary);
  }

  .bench-deltas {
    margin-top: var(--space-4);
    padding-top: var(--space-4);
    border-top: 1px solid var(--border-subtle);
  }

  .subsection-title {
    font-family: var(--font-display);
    font-size: var(--text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-secondary);
    margin-bottom: var(--space-3);
  }

  /* ── Change Sections (Software diff) ────────────────────────────── */
  .change-section {
    margin-bottom: var(--space-4);
  }

  .change-section:last-child {
    margin-bottom: 0;
  }

  .change-section-title {
    font-family: var(--font-display);
    font-size: var(--text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    margin-bottom: var(--space-2);
  }

  .change-added {
    color: var(--green);
  }

  .change-removed {
    color: var(--red);
  }

  .change-updated {
    color: var(--amber);
  }

  .change-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .change-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
  }

  .change-item.added {
    background: rgba(16, 185, 129, 0.06);
    border-left: 3px solid var(--green);
  }

  .change-item.removed {
    background: rgba(239, 68, 68, 0.06);
    border-left: 3px solid var(--red);
  }

  .change-name {
    font-weight: 500;
    color: var(--text-primary);
  }

  .change-detail {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .val-old {
    color: var(--red);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .val-new {
    color: var(--green);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  /* ── Capture Modal Extras ───────────────────────────────────────── */
  .modal-close {
    font-size: 20px;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--text-tertiary);
    cursor: pointer;
    transition: color var(--duration-fast);
  }

  .modal-close:hover {
    color: var(--text-primary);
  }

  .form-textarea {
    resize: vertical;
    min-height: 60px;
    font-family: var(--font-body);
  }

  .form-hint {
    font-size: 10px;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    margin-top: 2px;
  }

  /* Tag Input */
  .tag-input-wrap {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .tag-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .tag-removable {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding-right: 4px;
  }

  .tag-remove {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
    font-size: 14px;
    line-height: 1;
    padding: 0 2px;
    opacity: 0.7;
    transition: opacity var(--duration-fast);
  }

  .tag-remove:hover {
    opacity: 1;
  }

  /* Toggle Grid */
  .toggle-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .toggle-item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    cursor: pointer;
    transition: background 150ms var(--ease-smooth);
  }

  .toggle-item:hover {
    background: rgba(255, 255, 255, 0.03);
  }

  .toggle-label {
    font-size: var(--text-sm);
    color: var(--text-primary);
    user-select: none;
  }

  /* Capture Progress */
  .capture-progress {
    margin-top: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .capture-progress-text {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-align: center;
  }

  /* ── Spinner ────────────────────────────────────────────────────── */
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

  /* ── Error / Success Toast ──────────────────────────────────────── */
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

  .toast-icon {
    font-size: var(--text-lg);
    font-weight: 700;
    flex-shrink: 0;
  }

  .toast-dismiss {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
    border: none;
    background: transparent;
    color: var(--text-tertiary);
    cursor: pointer;
    font-size: 16px;
    padding: 0 4px;
    transition: color var(--duration-fast);
  }

  .toast-dismiss:hover {
    color: var(--text-primary);
  }

  /* ── Delete Confirm ─────────────────────────────────────────────── */
  .btn-danger {
    background: rgba(239, 68, 68, 0.1);
    border-color: rgba(239, 68, 68, 0.3);
    color: var(--red);
  }

  .btn-danger:hover {
    background: rgba(239, 68, 68, 0.2);
    border-color: var(--red);
  }

  /* ── Checkbox styling ───────────────────────────────────────────── */
  .data-table th input[type="checkbox"],
  .data-table td input[type="checkbox"] {
    accent-color: var(--cyan);
    width: 15px;
    height: 15px;
    cursor: pointer;
  }

  /* ── View Detail Panel ──────────────────────────────────────────── */
  .view-detail-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--space-3);
  }

  .view-detail-item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: var(--space-3);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .view-detail-label {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .view-detail-value {
    font-size: var(--text-sm);
    color: var(--text-primary);
    font-weight: 500;
    word-break: break-word;
  }

  .view-detail-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: var(--space-4) 0;
  }

  /* ── Responsive ─────────────────────────────────────────────────── */
  @media (max-width: 768px) {
    .compare-selectors {
      flex-direction: column;
      align-items: stretch;
    }

    .compare-vs {
      text-align: center;
      padding: 0;
    }

    .compare-selector {
      min-width: unset;
    }

    .health-delta-display {
      flex-direction: column;
    }

    .filters-row {
      flex-direction: column;
      align-items: stretch;
    }

    .search-input {
      width: 100%;
    }

    .bulk-actions {
      margin-left: 0;
    }

    .metric-delta-grid {
      grid-template-columns: repeat(2, 1fr);
    }

    .toggle-grid {
      grid-template-columns: repeat(2, 1fr);
    }
  }

  @media (max-width: 480px) {
    .metric-delta-grid {
      grid-template-columns: 1fr;
    }

    .toggle-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
