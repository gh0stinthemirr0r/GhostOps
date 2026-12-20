import type { TelemetryPoint } from '$stores/telemetry';

export type Metric = 'cpu' | 'gpu' | 'memory' | 'rx' | 'tx';
export const colors = {cpu:'var(--cyan)', gpu:'var(--magenta)', memory:'var(--violet)', rx:'var(--green)', tx:'var(--blue)'};

// Preserve gaps when a sensor is unavailable or the collector was paused.
export function trace(points: (TelemetryPoint & {temp?: number | null})[], metric: Metric | 'temp', start: number, end: number, min = 0, max = 100) {
  const spans: string[] = [];
  let segment = '';
  let prevX = 0, prevY = 0, last = 0, firstX = 0;
  const interval = (end-start) / Math.max(points.length-1, 1);
  let fill = '';
  function finish() {
    if (segment) {
      spans.push(segment);
      fill += segment + 'L' + prevX + ' 100L' + firstX + ' 100Z';
      segment = '';
    }
  }
  for (const p of points) {
    const value = p[metric];
    if (value == null || p.timestamp - last > Math.max(5000, interval * 3)) finish();
    if (value == null) continue;
    const x = Math.round(1000 * (p.timestamp-start) / Math.max(1,end-start));
    const y = Math.round(1000 * (max-value) / Math.max(.01,max-min)) / 10;
    if (segment) {
      const mid = (x+prevX)/2;
      segment += 'C' + mid + ' ' + prevY + ' ' + mid + ' ' + y + ' ' + x + ' ' + y;
    } else {
      firstX = x;
      segment = 'M' + x + ' ' + y;
    }
    last = p.timestamp;
    prevX = x;
    prevY = y;
  }
  finish();
  return { line:spans.join(''), fill };
}


