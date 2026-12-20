export function formatBytes(bytes: number, decimals: number = 1): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(k)), sizes.length - 1);
  return parseFloat((bytes / Math.pow(k, i)).toFixed(decimals)) + ' ' + sizes[i];
}

export function formatBytesPerSec(bytes: number): string {
  return formatBytes(bytes) + '/s';
}

export function formatVramMb(mb: number): string {
  if (!Number.isFinite(mb) || mb <= 0) return '0 MB';
  if (mb > 1024) {
    const gb = mb / 1024;
    return `${Number.isInteger(gb) ? gb : gb.toFixed(gb >= 10 ? 1 : 2)} GB`;
  }
  return `${Math.round(mb)} MB`;
}

export function formatVramPair(usedMb: number, totalMb: number): { value: string; unit: string } {
  const safeUsed = Number.isFinite(usedMb) && usedMb > 0 ? usedMb : 0;
  const safeTotal = Number.isFinite(totalMb) && totalMb > 0 ? totalMb : 0;
  if (safeTotal > 1024 || safeUsed > 1024) {
    const usedGb = (safeUsed / 1024).toFixed(safeUsed >= 10240 ? 1 : 2);
    const totalGbNum = safeTotal / 1024;
    const totalGb = Number.isInteger(totalGbNum) ? String(totalGbNum) : totalGbNum.toFixed(1);
    return { value: usedGb, unit: `/ ${totalGb} GB` };
  }
  return { value: String(Math.round(safeUsed)), unit: `/ ${Math.round(safeTotal)} MB` };
}

export function formatUptime(bootTime: string): string {
  const boot = new Date(bootTime).getTime();
  if (!Number.isFinite(boot)) return '—';
  const now = Date.now();
  const diff = Math.max(0, Math.floor((now - boot) / 1000));
  const days = Math.floor(diff / 86400);
  const hours = Math.floor((diff % 86400) / 3600);
  const mins = Math.floor((diff % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h ${mins}m`;
  if (hours > 0) return `${hours}h ${mins}m`;
  return `${mins}m`;
}

export function normalizeBenchmarkTestType(testName: string): string {
  const lower = testName.toLowerCase();
  if (lower === 'cpu_integer' || lower.includes('integer') || lower.includes('n-queens')) {
    return 'cpu_integer';
  }
  if (lower === 'cpu_float' || lower.includes('float') || lower.includes('matmul')) {
    return 'cpu_float';
  }
  if (lower === 'memory' || lower.includes('memory')) {
    return 'memory';
  }
  if (lower === 'stability' || lower.includes('stability')) {
    return 'stability';
  }
  return testName;
}

export function formatPeerStatus(status: import('$types/ghost').PeerStatus): string {
  if (typeof status === 'string') return status;
  if (status && typeof status === 'object' && 'Error' in status) {
    return `Error: ${status.Error}`;
  }
  return 'Unknown';
}

export function formatFrequency(mhz: number): string {
  return mhz >= 1000 ? (mhz / 1000).toFixed(1) + ' GHz' : mhz + ' MHz';
}

export function formatTemp(celsius: number | null): string {
  return celsius !== null ? celsius.toFixed(0) + '\u00B0C' : '\u2014';
}

export function formatPercent(value: number, decimals: number = 1): string {
  return value.toFixed(decimals) + '%';
}

export function relativeTime(isoString: string): string {
  const diff = Math.floor((Date.now() - new Date(isoString).getTime()) / 1000);
  if (diff < 5) return 'just now';
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

export function statusFromPercent(
  value: number,
  warnThreshold: number = 75,
  critThreshold: number = 90
): 'ok' | 'warning' | 'critical' {
  if (value >= critThreshold) return 'critical';
  if (value >= warnThreshold) return 'warning';
  return 'ok';
}

export function sensorStatusColor(status: string): string {
  switch (status) {
    case 'Normal': return 'var(--green)';
    case 'Warning': return 'var(--amber)';
    case 'Critical': return 'var(--red)';
    default: return 'var(--text-tertiary)';
  }
}

export function computeHealthScore(snapshot: import('$types/ghost').SystemSnapshot): number {
  let score = 0;
  let totalWeight = 0;

  // CPU Temperature (20%)
  const cpuTemp = snapshot.cpu_metrics.temperature_celsius;
  if (cpuTemp !== null) {
    const tjMax = 100;
    const cpuTempScore = cpuTemp < 60 ? 100 : Math.max(0, 100 - ((cpuTemp - 60) / (tjMax - 60)) * 100);
    score += cpuTempScore * 0.20;
    totalWeight += 0.20;
  }

  // CPU Usage (15%)
  const cpuUsage = snapshot.cpu_metrics.global_usage_percent;
  const cpuUsageScore = cpuUsage < 50 ? 100 : Math.max(0, 100 - ((cpuUsage - 50) / 50) * 100);
  score += cpuUsageScore * 0.15;
  totalWeight += 0.15;

  // GPU Temperature (15%)
  if (snapshot.gpu_metrics.length > 0) {
    const gpuTemp = snapshot.gpu_metrics[0].temperature_celsius;
    const gpuTempScore = gpuTemp < 70 ? 100 : Math.max(0, 100 - ((gpuTemp - 70) / 30) * 100);
    score += gpuTempScore * 0.15;
    totalWeight += 0.15;
  }

  // Memory Usage (15%)
  const memUsage = snapshot.memory.usage_percent;
  const memScore = memUsage < 70 ? 100 : Math.max(0, 100 - ((memUsage - 70) / 29) * 100);
  score += memScore * 0.15;
  totalWeight += 0.15;

  // Disk Health (15%)
  if (snapshot.disk_metrics.length > 0) {
    const worstDisk = snapshot.disk_metrics.reduce((worst, d) => {
      if (d.smart_status === 'Critical') return 0;
      if (d.smart_status === 'Warning') return Math.min(worst, 50);
      return worst;
    }, 100);
    score += worstDisk * 0.15;
    totalWeight += 0.15;
  }

  // Disk Space (10%)
  if (snapshot.disks.length > 0) {
    const worstSpace = snapshot.disks.reduce((worst, d) => {
      if (d.total_bytes <= 0) return worst;
      const used = ((d.total_bytes - d.available_bytes) / d.total_bytes) * 100;
      const diskScore = used < 80 ? 100 : Math.max(0, 100 - ((used - 80) / 19) * 100);
      return Math.min(worst, diskScore);
    }, 100);
    score += worstSpace * 0.10;
    totalWeight += 0.10;
  }

  // Battery (10%)
  if (snapshot.battery) {
    const charge = snapshot.battery.charge_percent;
    const batScore = charge > 50 ? 100 : Math.max(0, (charge / 50) * 100);
    score += batScore * 0.10;
    totalWeight += 0.10;
  }

  return totalWeight > 0 ? Math.round(score / totalWeight * (1 / 1)) : 85;
}

export function formatScanDate(value: string | null | undefined): string {
  if (!value) return '—';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString(undefined, {
    day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23'
  });
}
