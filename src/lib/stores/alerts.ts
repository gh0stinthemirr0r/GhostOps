import { writable, derived } from 'svelte/store';
import {
  getAlertRules, getActiveAlerts, getAlertHistory,
  createAlertRule, deleteAlertRule, toggleAlertRule,
  acknowledgeAlert as ackAlert
} from '$api/tauri';
import type { AlertRule, Alert } from '$types/ghost';

export const alertRules = writable<AlertRule[]>([]);
export const activeAlerts = writable<Alert[]>([]);
export const alertHistory = writable<Alert[]>([]);
export const alertsLoading = writable<boolean>(false);
export const alertError = writable<string | null>(null);

export const criticalAlerts = derived(activeAlerts, $a =>
  $a.filter(a => (a.severity === 'Critical' || a.severity === 'Emergency') && !a.acknowledged)
);
export const warningAlerts = derived(activeAlerts, $a =>
  $a.filter(a => a.severity === 'Warning' && !a.acknowledged)
);
export const alertCount = derived(activeAlerts, $a =>
  $a.filter(a => !a.acknowledged).length
);
export const enabledRuleCount = derived(alertRules, $r =>
  $r.filter(r => r.enabled).length
);

export async function loadAlertRules() {
  try {
    const rules = await getAlertRules();
    alertRules.set(rules);
  } catch (err) {
    console.error('[GhostOps] Failed to load alert rules:', err);
  }
}

export async function loadActiveAlerts() {
  try {
    const alerts = await getActiveAlerts();
    activeAlerts.set(alerts);
  } catch (err) {
    console.error('[GhostOps] Failed to load active alerts:', err);
  }
}

export async function loadAlertHistory(hours: number = 24) {
  alertsLoading.set(true);
  try {
    const history = await getAlertHistory(hours);
    alertHistory.set(history);
  } catch (err) {
    alertError.set(err instanceof Error ? err.message : String(err));
  } finally {
    alertsLoading.set(false);
  }
}

export async function addRule(
  name: string, sensorCategory: string, condition: string,
  threshold: number, severity: string, cooldownSecs: number
) {
  try {
    const rule = await createAlertRule(
      name, sensorCategory, condition, threshold, severity, cooldownSecs
    );
    alertRules.update(arr => [...arr, rule]);
    return rule;
  } catch (err) {
    alertError.set(err instanceof Error ? err.message : String(err));
    return null;
  }
}

export async function removeRule(ruleId: string) {
  try {
    await deleteAlertRule(ruleId);
    alertRules.update(arr => arr.filter(r => r.id !== ruleId));
  } catch (err) {
    alertError.set(err instanceof Error ? err.message : String(err));
  }
}

export async function toggleRule(ruleId: string, enabled: boolean) {
  try {
    await toggleAlertRule(ruleId, enabled);
    alertRules.update(arr =>
      arr.map(r => r.id === ruleId ? { ...r, enabled } : r)
    );
  } catch (err) {
    alertError.set(err instanceof Error ? err.message : String(err));
  }
}

export async function acknowledgeAlert(alertId: string) {
  try {
    await ackAlert(alertId);
    activeAlerts.update(arr =>
      arr.map(a => a.id === alertId ? { ...a, acknowledged: true } : a)
    );
  } catch (err) {
    alertError.set(err instanceof Error ? err.message : String(err));
  }
}
