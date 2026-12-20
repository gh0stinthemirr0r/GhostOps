import { writable } from 'svelte/store';
import { exportReport, getExportHistory } from '$api/tauri';
import type { ExportRecord } from '$types/ghost';

export const exportHistory = writable<ExportRecord[]>([]);
export const activeExport = writable<string | null>(null);
export const lastExportPath = writable<string | null>(null);
export const exportError = writable<string | null>(null);

export async function loadExportHistory() {
  try {
    const history = await getExportHistory();
    exportHistory.set(history);
  } catch (err) {
    console.error('[GhostOps] Failed to load export history:', err);
  }
}

export async function triggerExport(
  format: string,
  title: string = 'GhostOps Report'
): Promise<string | null> {
  activeExport.set(format);
  exportError.set(null);

  try {
    const path = await exportReport(format, title);
    lastExportPath.set(path);
    activeExport.set(null);
    await loadExportHistory();
    return path;
  } catch (err) {
    exportError.set(err instanceof Error ? err.message : String(err));
    activeExport.set(null);
    return null;
  }
}
