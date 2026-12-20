import { writable } from 'svelte/store';
import type { NavRoute } from '$types/ghost';

export const activeRoute = writable<NavRoute>('dashboard');
export const sidebarCollapsed = writable<boolean>(false);
export const showCommandPalette = writable<boolean>(false);
export const showNotificationDrawer = writable<boolean>(false);
export const showExportModal = writable<boolean>(false);
export const showAlertDetail = writable<string | null>(null);
export const currentTimeWindow = writable<number>(1); // hours
export const clockTime = writable<string>('');
export const cyberFxEnabled = writable<boolean>(true);

export function initCyberFx() {
  try {
    const saved = localStorage.getItem('ghostops-3d-scene');
    if (saved !== null) cyberFxEnabled.set(saved === 'true');
  } catch {}
}

export function toggleCyberFx() {
  cyberFxEnabled.update(v => {
    const next = !v;
    try {
      localStorage.setItem('ghostops-3d-scene', String(next));
    } catch {}
    return next;
  });
}

// Live clock updater
export function startClock() {
  const update = () => {
    clockTime.set(new Date().toLocaleTimeString('en-US', {
      hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit'
    }));
  };
  update();
  return setInterval(update, 1000);
}
