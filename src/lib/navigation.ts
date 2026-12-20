import Dashboard from '@lucide/svelte/icons/layout-dashboard';
import Monitor from '@lucide/svelte/icons/monitor';
import Cpu from '@lucide/svelte/icons/cpu';
import Gpu from '@lucide/svelte/icons/gpu';
import Memory from '@lucide/svelte/icons/memory-stick';
import Storage from '@lucide/svelte/icons/hard-drive';
import Network from '@lucide/svelte/icons/network';
import Sensors from '@lucide/svelte/icons/activity';
import Processes from '@lucide/svelte/icons/list-tree';
import Software from '@lucide/svelte/icons/boxes';
import Security from '@lucide/svelte/icons/shield-check';
import Profiler from '@lucide/svelte/icons/scan-line';
import Benchmarks from '@lucide/svelte/icons/gauge';
import Reports from '@lucide/svelte/icons/chart-no-axes-combined';
import Snapshots from '@lucide/svelte/icons/camera';
import Fleet from '@lucide/svelte/icons/server';
import Alerts from '@lucide/svelte/icons/bell-ring';
import Api from '@lucide/svelte/icons/square-terminal';
import Settings from '@lucide/svelte/icons/settings';
import type { NavRoute } from '$types/ghost';

export const icons = {
  dashboard: Dashboard, hardware: Monitor, cpu: Cpu, gpu: Gpu, memory: Memory,
  storage: Storage, network: Network, sensors: Sensors, processes: Processes,
  software: Software, security: Security, profiler: Profiler, benchmarks: Benchmarks,
  reports: Reports, snapshots: Snapshots, fleet: Fleet, alerts: Alerts, api: Api,
  settings: Settings
} satisfies Record<NavRoute, typeof Cpu>;

export const groups: {name: string; routes: NavRoute[]}[] = [
  { name: 'Monitoring', routes: ['dashboard','hardware','cpu','gpu','memory','storage','network','sensors'] },
  { name: 'System', routes: ['processes','software','security','profiler'] },
  { name: 'Tools', routes: ['benchmarks','reports','snapshots','fleet','alerts','api'] }
];
export const routes = Object.keys(icons) as NavRoute[];

