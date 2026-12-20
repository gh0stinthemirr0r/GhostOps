import { writable, derived } from 'svelte/store';
import { runBenchmark, getBenchmarkHistory } from '$api/tauri';
import { normalizeBenchmarkTestType } from '$lib/utils/format';
import type { BenchmarkResult } from '$types/ghost';

export const benchmarkResults = writable<BenchmarkResult[]>([]);
export const activeBenchmark = writable<string | null>(null);
export const benchmarkProgress = writable<number>(0);
export const benchmarkError = writable<string | null>(null);

export const latestByTest = derived(benchmarkResults, $results => {
  const map = new Map<string, BenchmarkResult>();
  for (const r of $results) {
    const key = normalizeBenchmarkTestType(r.test_name);
    const existing = map.get(key);
    if (!existing || r.timestamp > existing.timestamp) {
      map.set(key, r);
    }
  }
  return map;
});

export const bestByTest = derived(benchmarkResults, $results => {
  const map = new Map<string, BenchmarkResult>();
  for (const r of $results) {
    const key = normalizeBenchmarkTestType(r.test_name);
    const existing = map.get(key);
    if (!existing || r.score > existing.score) {
      map.set(key, r);
    }
  }
  return map;
});

export async function loadBenchmarkHistory() {
  try {
    const history = await getBenchmarkHistory();
    benchmarkResults.set(history);
  } catch (err) {
    console.error('[GhostOps] Failed to load benchmark history:', err);
  }
}

export async function executeBenchmark(
  testType: string,
  durationSecs: number = 10
): Promise<BenchmarkResult | null> {
  activeBenchmark.set(testType);
  benchmarkProgress.set(0);
  benchmarkError.set(null);

  try {
    const result = await runBenchmark(testType, durationSecs);
    benchmarkResults.update(arr => [...arr, result]);
    activeBenchmark.set(null);
    benchmarkProgress.set(100);
    return result;
  } catch (err) {
    benchmarkError.set(err instanceof Error ? err.message : String(err));
    activeBenchmark.set(null);
    return null;
  }
}
