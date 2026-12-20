import { writable, derived, get } from 'svelte/store';
import { getSnapshot, getSensorHistory, GhostApiError, isTauri } from '$api/tauri';
import type { DiskMetrics, SystemSnapshot } from '$types/ghost';

// ── Core Snapshot Store ────────────────────────────────────────────
export const snapshot = writable<SystemSnapshot | null>(null);
export const snapshotError = writable<string | null>(null);
export const lastPollTime = writable<number>(0);
export const pollCount = writable<number>(0);
export const isPaused = writable<boolean>(false);
export const demoMode = writable(false);

// One clock for every chart. A missing reading is a gap, not an idle machine.
const HISTORY_MS = 5 * 60_000;
const clock = new Intl.DateTimeFormat('en-GB', { timeStyle: 'medium', hourCycle: 'h23' });

export interface TelemetryPoint {
  timestamp: number; // Unix milliseconds
  cpu: number;
  memory: number;
  gpu: number | null;
  rx: number | null; // bytes per second
  tx: number | null;
}

interface Sample extends TelemetryPoint {
  time: string;
  cpuTemp: number | null;
  cores?: number[];
  gpus: { usage: number; temp: number | null }[];
  disk?: { read: number; write: number };
}

const samples = writable<Sample[]>([]);
export const telemetryHistory = derived(samples, (points): TelemetryPoint[] => points);
export const cpuHistory = derived(samples, points =>
  points.map(({ time, cpu, cpuTemp, cores }) => ({ time, usage: cpu, temp: cpuTemp, cores }))
);
export const memoryHistory = derived(samples, points =>
  points.map(({ time, memory }) => ({ time, usage: memory }))
);
export const networkHistory = derived(samples, points =>
  points.flatMap(({ time, tx, rx }) => tx === null || rx === null ? [] : [{ time, tx, rx }])
);
export const diskHistory = derived(samples, points =>
  points.flatMap(({ time, disk }) => disk ? [{ time, ...disk }] : [])
);
export const gpuHistoryByIndex = derived(samples, points => {
  const history: Record<number, { time: string; usage: number; temp: number }[]> = {};
  for (const { time, gpus } of points) {
    gpus.forEach(({ usage, temp }, index) => {
      (history[index] ??= []).push({ time, usage, temp: temp ?? NaN });
    });
  }
  return history;
});
export const gpuHistory = derived(gpuHistoryByIndex, byIndex => byIndex[0] ?? []);

// Queue depth is present even when a sampled Windows drive is idle.
// Also accept collectors that send rates without queue information.
export function hasDiskCounters(d: DiskMetrics) {
  return d.queue_depth != null || d.read_bytes_per_sec > 0 || d.write_bytes_per_sec > 0 ||
    d.iops_read > 0 || d.iops_write > 0;
}

// The Rust collector already divides byte deltas by elapsed time.
function sampleFrom(snap: SystemSnapshot): Sample {
  const timestamp = Date.parse(snap.timestamp);
  const gpus = snap.gpu_metrics.map(g => ({
    usage: g.gpu_usage_percent,
    temp: g.temperature_celsius > 0 ? g.temperature_celsius : null
  }));
  const network = snap.network_metrics;
  const disks = snap.disk_metrics.filter(hasDiskCounters);
  return {
    timestamp, time: clock.format(timestamp),
    cpu: snap.cpu_metrics.global_usage_percent, cpuTemp: snap.cpu_metrics.temperature_celsius,
    cores: snap.cpu_metrics.per_core_usage, memory: snap.memory.usage_percent,
    gpus, gpu: gpus[0]?.usage ?? null,
    disk: disks.length ? {
      read: disks.reduce((sum, d) => sum + d.read_bytes_per_sec, 0),
      write: disks.reduce((sum, d) => sum + d.write_bytes_per_sec, 0)
    } : undefined,
    rx: network.length ? network.reduce((sum, n) => sum + n.bytes_received, 0) : null,
    tx: network.length ? network.reduce((sum, n) => sum + n.bytes_sent, 0) : null
  };
}

// Sensor history is lightweight compared with hundreds of full snapshots.
// These sensors share the collector timestamp. No network or per-core values
// are persisted as sensors, so only use those from this session's snapshots.
async function recentSamples(snap: SystemSnapshot): Promise<Sample[]> {
  const ids = new Set(snap.sensors.map(s => s.sensor_id));
  async function readings(id: string) {
    const rows = ids.has(id) ? await getSensorHistory(id, HISTORY_MS / 3_600_000).catch(() => []) : [];
    return new Map(rows.map(r => [Date.parse(r.timestamp), r.value]));
  }
  const [cpu, memory, gpu, cpuTemp, gpuTemp] = await Promise.all([
    readings('cpu_usage_total'), readings('mem_usage_pct'), readings('gpu_0_usage'),
    readings('cpu_temp_pkg'), readings('gpu_0_temp')
  ]);
  const points: Sample[] = [];
  const boot = Date.parse(snap.identity.boot_time);
  for (const [timestamp, usage] of cpu) {
    const mem = memory.get(timestamp);
    if (!Number.isFinite(timestamp) || timestamp < boot || mem == null) continue;
    const load = gpu.get(timestamp);
    points.push({
      timestamp, time: clock.format(timestamp), cpu: usage, memory: mem,
      gpu: load ?? null, cpuTemp: cpuTemp.get(timestamp) ?? null,
      gpus: load == null ? [] : [{ usage: load, temp: gpuTemp.get(timestamp) ?? null }],
      rx: null, tx: null
    });
  }
  return points;
}

// ── Derived Convenience Stores ─────────────────────────────────────
export const cpuUsage = derived(snapshot, $s => $s?.cpu_metrics.global_usage_percent ?? 0);
export const cpuTemp = derived(snapshot, $s => $s?.cpu_metrics.temperature_celsius ?? null);
export const gpuUsage = derived(snapshot, $s => $s?.gpu_metrics[0]?.gpu_usage_percent ?? 0);
export const gpuTemp = derived(snapshot, $s => $s?.gpu_metrics[0]?.temperature_celsius ?? 0);
export const memUsage = derived(snapshot, $s => $s?.memory.usage_percent ?? 0);
export const memUsedGb = derived(snapshot, $s =>
  $s ? ($s.memory.used_bytes / 1073741824).toFixed(1) : '0'
);
export const memTotalGb = derived(snapshot, $s =>
  $s ? ($s.memory.total_bytes / 1073741824).toFixed(1) : '0'
);
export const vramUsage = derived(snapshot, $s => {
  const g = $s?.gpu_metrics[0];
  return g && g.vram_total_mb > 0 ? (g.vram_used_mb / g.vram_total_mb) * 100 : 0;
});
export const totalNetTx = derived(snapshot, $s =>
  $s?.network_metrics.reduce((sum, n) => sum + n.bytes_sent, 0) ?? 0
);
export const totalNetRx = derived(snapshot, $s =>
  $s?.network_metrics.reduce((sum, n) => sum + n.bytes_received, 0) ?? 0
);
export const sensorCount = derived(snapshot, $s => $s?.sensors.length ?? 0);
// sysinfo reports 100% per busy logical CPU. Preview values already represent
// whole-machine capacity. Keep the original snapshot intact for exports.
export const processRows = derived([snapshot, demoMode], ([$s, demo]) => {
  if (!$s) return [];
  const capacity = demo ? 1 : Math.max(1, $s.cpu_info.logical_cores || $s.cpu_metrics.per_core_usage.length);
  const windows = /\bwindows\b/i.test($s.identity.os_name);
  return $s.processes
    .filter(p => !(windows && p.pid === 0 && /\bidle\b/i.test(p.name)))
    .map(p => ({
      ...p,
      cpu_usage: Math.max(0, Math.min(100, p.cpu_usage / capacity))
    }));
});
export const processCount = derived(processRows, rows => rows.length);
export const alertSensors = derived(snapshot, $s =>
  $s?.sensors.filter(s => s.status === 'Warning' || s.status === 'Critical') ?? []
);

// ── Polling Engine ─────────────────────────────────────────────────
let timer: ReturnType<typeof setTimeout> | undefined;
let currentIntervalMs = 1000;
let generation = 0;
let source: string | undefined;
let retryAt = 0;
let startedAt = 0;
let failures = 0;
let running = false;

export function startPolling(intervalMs = 1000) {
  const interval = Number.isFinite(intervalMs) ? Math.max(250, intervalMs) : 1000;
  if (running && interval === currentIntervalMs) return;
  currentIntervalMs = interval;
  stopPolling();
  if (get(isPaused)) return;
  running = true;
  startedAt = Date.now();
  void poll(generation);
}

export function stopPolling() {
  // A prior request may still resolve after pause, route teardown or restart.
  generation++;
  running = false;
  clearTimeout(timer);
}

export function togglePause() {
  const paused = !get(isPaused);
  isPaused.set(paused);
  if (paused) stopPolling();
  else startPolling(currentIntervalMs);
}

export async function retryLive(): Promise<boolean> {
  retryAt = 0;
  failures = 0;
  if (get(isPaused)) return false;
  stopPolling();
  running = true;
  return poll(generation);
}

async function poll(run: number): Promise<boolean> {
  const started = Date.now();
  let nextDelay = currentIntervalMs;
  try {
    let snap: SystemSnapshot | undefined;
    let seed: Sample[] = [];
    if (isTauri() || started >= retryAt) {
      try {
        snap = await getSnapshot();
      } catch (error) {
        // Never replace live telemetry with a simulation after a disconnection.
        const apiStarting = error instanceof GhostApiError && error.detail === 'HTTP 503';
        if (!import.meta.env.DEV || isTauri() || apiStarting || (source && !get(demoMode))) throw error;
        if (run !== generation) return false;
        retryAt = Date.now() + 60_000;
      }
    }

    const demo = !snap;
    if (import.meta.env.DEV && !isTauri() && !snap) {
      const { previewValues, previewSnapshot } = await import('./preview');
      const now = Date.now();
      snap = previewSnapshot(now);
      if (!get(demoMode)) {
        for (let t = now - HISTORY_MS; t < now; t += 1000) {
          const point = previewValues(t);
          seed.push({
            ...point, time: clock.format(t), gpus: [{ usage: point.gpu, temp: point.gpuTemp }]
          });
        }
      }
    }
    if (!snap || run !== generation) return false;
    const point = sampleFrom(snap);
    const id = demo ? 'demo' : `live:${snap.identity.machine_id}:${snap.identity.boot_time}`;
    const switched = source !== id;
    const history = switched ? seed : get(samples);
    source = id;
    demoMode.set(demo);
    failures = 0;
    snapshotError.set(null);
    lastPollTime.set(Date.now());
    pollCount.update(n => n + 1);

    // The collector and UI use independent timers. Ignore repeated snapshots.
    if (history.at(-1)?.timestamp === point.timestamp) return !demo;
    const cutoff = point.timestamp - HISTORY_MS;
    samples.set([...history.filter(p => p.timestamp >= cutoff && p.timestamp < point.timestamp), point]);
    snapshot.set(snap);

    if (switched && !demo) {
      void recentSamples(snap).then(previous => {
        if (run !== generation || id !== source) return;
        const current = get(samples);
        const earliest = current.at(-1)!.timestamp - HISTORY_MS;
        const prefix = previous.filter(p => p.timestamp >= earliest && p.timestamp < current[0].timestamp);
        if (prefix.length) samples.set([...prefix, ...current]);
      }).catch(() => { /* History is optional. Keep collecting live samples. */ });
    }
    return !demo;
  } catch (err) {
    if (run !== generation) return false;
    const warmingUp = !source && err instanceof GhostApiError &&
      (err.detail === 'No snapshot available yet' || err.detail === 'HTTP 503');
    if (warmingUp && Date.now() - startedAt < Math.max(5000, currentIntervalMs * 2)) {
      nextDelay = Math.min(currentIntervalMs, 500);
    } else {
      snapshotError.set(err instanceof Error ? err.message : String(err));
      if (!isTauri()) nextDelay = Math.max(currentIntervalMs, Math.min(60_000, 1000 * 2 ** ++failures));
    }
    return false;
  } finally {
    if (run === generation) {
      const elapsed = Date.now() - started;
      timer = setTimeout(() => void poll(run), Math.max(100, nextDelay - elapsed));
    }
  }
}
