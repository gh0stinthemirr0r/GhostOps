import type { ProcessInfo, SensorReading, SystemSnapshot } from '$types/ghost';

// Only loaded by the Vite browser preview when the local API is unavailable.
const MiB = 1024 ** 2;
const GiB = 1024 ** 3;
const start = Date.now();
const boot = start - (3 * 24 + 7) * 3_600_000 - 14 * 60_000;

// Interpolate repeatable samples at several time scales so recent history and
// the current readings agree, even when the polling interval changes.
function noise(seconds: number, period: number, seed: number) {
  const sample = (index: number) => {
    const n = Math.sin(index * 71.53 + seed * 17.8) * 43758.5453;
    return n - Math.floor(n);
  };
  const x = seconds / period;
  const i = Math.floor(x);
  return sample(i) * (1 - (x - i)) + sample(i + 1) * (x - i);
}

export function previewValues(timestamp: number) {
  const t = (timestamp - start) / 1000;
  const cpu = 13 + 16 * noise(t, 12, 1) + 13 * noise(t, 2.4, 2) + 21 * noise(t, 1, 3) ** 4;
  const gpu = 23 + 25 * noise(t, 7, 4) + 12 * noise(t, 2, 5) + 16 * noise(t, 1, 6) ** 3;
  const memory = 56 + 10 * noise(t, 32, 7) + 3 * noise(t, 6, 8) + noise(t, 1, 9);
  const cpuTemp = Math.round(40 + cpu * 0.43);
  const gpuTemp = Math.round(43 + gpu * 0.42);
  const rx = Math.round(MiB * (3 + 9 * noise(t, 6, 10) + 8 * noise(t, 1, 11) ** 3));
  const tx = Math.round(MiB * (0.8 + 3 * noise(t, 5, 12) + 2 * noise(t, 1, 13) ** 2));
  const disk = {
    read: Math.round(MiB * (16 + 25 * noise(t, 5, 22) ** 2 + 12 * noise(t, 1, 23) ** 4)),
    write: Math.round(MiB * (3 + 9 * noise(t, 4, 24) + 7 * noise(t, 1, 25) ** 3))
  };
  const cores = Array.from({ length: 16 }, (_, i) => {
    const offset = 0.8 * noise(t, 2, Math.floor(i / 2) + 14);
    return cpu * (1 + (i % 2 ? -offset : offset));
  });
  return { timestamp, cpu, gpu, memory, cpuTemp, gpuTemp, rx, tx, cores, disk };
}

const tasks: [number, string, number, number, number | null][] = [
  // PID, name, share of CPU activity, working set in MiB, parent
  [8732, 'chrome.exe', 0.28, 2844, 1216],
  [6240, 'Code.exe', 0.21, 1530, 1216],
  [9344, 'node.exe', 0.16, 768, 6240],
  [1080, 'dwm.exe', 0.11, 214, null],
  [4192, 'Discord.exe', 0.08, 455, 1216],
  [5120, 'Spotify.exe', 0.06, 380, 1216],
  [4228, 'ghostops.exe', 0.04, 142, 1216],
  [1216, 'explorer.exe', 0.03, 183, null],
  [1240, 'svchost.exe', 0.02, 106, null],
  [3432, 'SearchHost.exe', 0.01, 87, 1216]
];

export function previewSnapshot(now: number): SystemSnapshot {
  const { cpu, gpu, memory, cpuTemp, gpuTemp, rx, tx, cores, disk } = previewValues(now);
  const timestamp = new Date(now).toISOString();
  const elapsed = (now - boot) / 1000;
  const used = Math.round(32 * GiB * memory / 100);
  const vram = Math.round(5000 + 35 * gpu);
  const cpuPower = Math.round(18 + cpu * 1.2);
  const gpuPower = Math.round(28 + gpu * 2.9);
  const voltage = 1.05 + cpu / 200;
  const fan = 900 + gpuTemp * 9;
  const gpuClock = Math.round(1860 + gpu * 8);
  const processes: ProcessInfo[] = tasks.map(([pid, name, share, mb, parent_pid], i) => ({
    pid, name, cpu_usage: cpu * share, memory_bytes: mb * MiB, parent_pid,
    disk_read_bytes: Math.round(16 * MiB * share), disk_write_bytes: Math.round(3 * MiB * share),
    status: 'Running', start_time: new Date(boot + (10 - i) * 52000).toISOString(),
    user: parent_pid ? 'Demo' : 'SYSTEM', thread_count: 16 + 2 * i, handle_count: 400 + 15 * i
  }));
  function sensor(sensor_id: string, label: string, category: SensorReading['category'],
    value: number, unit: string, critical_threshold: number | null = null): SensorReading {
    return { timestamp, sensor_id, label, category, value, unit, min_value: null,
      max_value: null, critical_threshold, status: 'Normal' };
  }
  return {
    timestamp,
    identity: {
      hostname: 'GHOST-01', os_name: 'Windows 11 Pro', os_version: '24H2', os_arch: 'x86_64',
      kernel_version: '10.0.26100', machine_id: 'preview', boot_time: new Date(boot).toISOString(),
      local_ip: '192.0.2.24', domain: null
    },
    cpu_info: {
      model_name: 'AMD Ryzen 7 7800X3D', vendor: 'AMD', architecture: 'x86_64',
      physical_cores: 8, logical_cores: 16, base_frequency_mhz: 4200,
      cache_l1: 512, cache_l2: 8 * 1024, cache_l3: 96 * 1024,
      instruction_sets: ['SSE', 'SSE2', 'SSE3', 'SSSE3', 'SSE4.1', 'SSE4.2', 'AVX', 'AVX2', 'FMA3', 'AES-NI'],
      microcode_version: null
    },
    cpu_metrics: {
      timestamp, global_usage_percent: cpu, per_core_usage: cores,
      per_core_frequency_mhz: cores.map(load => Math.round(3800 + 12 * load)),
      temperature_celsius: cpuTemp, per_core_temperature: cores.map(load => Math.round(40 + load * 0.43)),
      voltage, power_draw_watts: cpuPower, throttle_detected: false
    },
    gpu_info: [{
      name: 'NVIDIA GeForce RTX 4080', vendor: 'NVIDIA', driver_version: '572.42', vram_total_mb: 16384,
      pcie_gen: 4, pcie_width: 16, cuda_cores: 9728, compute_capability: '8.9'
    }],
    gpu_metrics: [{
      timestamp, gpu_usage_percent: gpu, vram_used_mb: vram, vram_total_mb: 16384,
      temperature_celsius: gpuTemp, fan_speed_percent: Math.round(gpuTemp * 0.7),
      power_draw_watts: gpuPower, power_limit_watts: 320, clock_core_mhz: gpuClock,
      clock_memory_mhz: 11201, encoder_usage_percent: 0, decoder_usage_percent: 4,
      pcie_throughput_tx_kbps: null, pcie_throughput_rx_kbps: null
    }],
    memory: {
      timestamp, total_bytes: 32 * GiB, used_bytes: used, available_bytes: 32 * GiB - used,
      usage_percent: memory, swap_total_bytes: 8 * GiB, swap_used_bytes: GiB, swap_usage_percent: 12.5,
      page_faults_per_sec: null, commit_charge_bytes: used + GiB, commit_limit_bytes: 40 * GiB
    },
    disks: [{
      name: 'System', mount_point: 'C:\\', file_system: 'NTFS', disk_type: 'NVMe',
      total_bytes: 1920 * GiB, available_bytes: 720 * GiB, is_removable: false,
      serial_number: null, model: 'Samsung 990 PRO'
    }],
    disk_metrics: [{
      timestamp, disk_name: 'System', read_bytes_per_sec: disk.read, write_bytes_per_sec: disk.write,
      iops_read: 2048, iops_write: 384, latency_read_ms: 0.3, latency_write_ms: 0.5,
      queue_depth: 1, usage_percent: 62.5, temperature_celsius: 38, smart_status: 'Healthy'
    }],
    networks: [{
      name: 'Ethernet', mac_address: '02:00:00:00:00:24', ip_addresses: ['192.0.2.24'],
      speed_mbps: 1000, interface_type: 'Ethernet', is_up: true
    }],
    network_metrics: [{
      timestamp, interface_name: 'Ethernet', bytes_sent: tx, bytes_received: rx,
      packets_sent: Math.floor(elapsed * 140), packets_received: Math.floor(elapsed * 400),
      errors_in: 0, errors_out: 0, bandwidth_usage_percent: (rx + tx) / 1_250_000
    }],
    sensors: [
      sensor('cpu_temp_pkg', 'CPU Package', 'Temperature', cpuTemp, '°C', 95),
      sensor('gpu_0_temp', 'GPU Core', 'Temperature', gpuTemp, '°C', 90),
      sensor('disk_0_temp', 'NVMe Drive', 'Temperature', 38, '°C', 70),
      sensor('cpu_usage_total', 'CPU Load', 'Utilization', cpu, '%', 95),
      sensor('gpu_0_usage', 'GPU Load', 'Utilization', gpu, '%', 95),
      sensor('mem_usage_pct', 'System Memory', 'Utilization', memory, '%', 95),
      sensor('cpu_fan', 'CPU Fan', 'FanSpeed', fan, 'RPM'),
      sensor('cpu_voltage', 'CPU Core', 'Voltage', voltage, 'V'),
      sensor('cpu_power', 'CPU Package', 'Power', cpuPower, 'W'),
      sensor('gpu_0_power', 'GPU Board', 'Power', gpuPower, 'W', 320),
      sensor('gpu_0_clock_core', 'GPU Clock', 'Clock', gpuClock, 'MHz')
    ],
    processes, battery: null,
    motherboard: {
      manufacturer: 'ASUS', model: 'ROG STRIX B650E-F', bios_vendor: 'American Megatrends',
      bios_version: '3014', bios_date: null, chipset: 'B650E', serial_number: null
    }
  };
}
