<script lang="ts">
  import type { LucideIcon } from '@lucide/svelte';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Package from '@lucide/svelte/icons/package';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import Settings from '@lucide/svelte/icons/settings';
  import Rocket from '@lucide/svelte/icons/rocket';
  import Usb from '@lucide/svelte/icons/usb';
  import Speaker from '@lucide/svelte/icons/speaker';
  import Mic from '@lucide/svelte/icons/mic';
  import InfoRow from '$components/InfoRow.svelte';
  import InfoSection from '$components/InfoSection.svelte';
  import { snapshot, retryLive } from '$stores/telemetry';
  import { isTauri } from '$api/tauri';
  import { getInstalledSoftware, getLoadedDrivers, getSystemServices, getStartupEntries, getUsbDevices, getMonitors, getAudioEndpoints, refreshInventory } from '$api/tauri';
  import { formatBytes, formatUptime, formatFrequency, formatVramMb } from '$lib/utils/format';
  import type { InstalledProgram, DriverInfo, ServiceInfo, StartupEntry, UsbDevice, MonitorInfo, AudioEndpoint } from '$types/ghost';
  import { onMount, onDestroy } from 'svelte';

  // ── Active tab state ───────────────────────────────────────────
  type ProfilerTab = 'hardware' | 'software' | 'drivers' | 'services' | 'startup' | 'devices';
  const desktop = isTauri();
  let activeTab = $state<ProfilerTab>('hardware');

  // ── Refresh state ────────────────────────────────────────────────
  let refreshing = $state(false);
  let copyStatus = $state<'idle' | 'copied' | 'error'>('idle');
  let copyTimer: ReturnType<typeof setTimeout>;
  onDestroy(() => clearTimeout(copyTimer));

  // ── Phase 10 Inventory State ────────────────────────────────────
  let installedSoftware = $state<InstalledProgram[]>([]);
  let loadedDrivers = $state<DriverInfo[]>([]);
  let systemServices = $state<ServiceInfo[]>([]);
  let startupEntries = $state<StartupEntry[]>([]);
  let usbDevices = $state<UsbDevice[]>([]);
  let monitors = $state<MonitorInfo[]>([]);
  let audioEndpoints = $state<AudioEndpoint[]>([]);
  let inventoryLoading = $state(false);
  let inventoryLastScan = $state<string | null>(null);

  // ── Software tab state ──────────────────────────────────────────
  let softwareSearch = $state('');
  let softwareSortCol = $state<'name' | 'version' | 'publisher' | 'install_date' | 'size'>('name');
  let softwareSortAsc = $state(true);

  // ── Services tab state ──────────────────────────────────────────
  let servicesSearch = $state('');

  // ── Devices tab state ───────────────────────────────────────────
  let usbExpanded = $state(true);
  let monitorsExpanded = $state(true);
  let audioExpanded = $state(true);

  async function fetchInventoryData() {
    inventoryLoading = true;
    try {
      const [swRes, drRes, svcRes, startRes, usbRes, monRes, audioRes] = await Promise.allSettled([
        getInstalledSoftware(),
        getLoadedDrivers(),
        getSystemServices(),
        getStartupEntries(),
        getUsbDevices(),
        getMonitors(),
        getAudioEndpoints()
      ]);
      if (swRes.status === 'fulfilled') installedSoftware = swRes.value;
      if (drRes.status === 'fulfilled') loadedDrivers = drRes.value;
      if (svcRes.status === 'fulfilled') systemServices = svcRes.value;
      if (startRes.status === 'fulfilled') startupEntries = startRes.value;
      if (usbRes.status === 'fulfilled') usbDevices = usbRes.value;
      if (monRes.status === 'fulfilled') monitors = monRes.value;
      if (audioRes.status === 'fulfilled') audioEndpoints = audioRes.value;
      inventoryLastScan = new Date().toISOString();
    } catch {
      // Errors handled per-call
    }
    inventoryLoading = false;
  }

  async function refreshSnapshot() {
    refreshing = true;
    try {
      await Promise.allSettled([
        retryLive(),
        fetchInventoryData()
      ]);
    } catch {
      // Handled by telemetry store error state
    }
    refreshing = false;
  }

  async function doRefreshInventory() {
    inventoryLoading = true;
    try {
      await refreshInventory();
      await fetchInventoryData();
    } catch {
      // handled
    }
    inventoryLoading = false;
  }

  onMount(() => {
    if (desktop) fetchInventoryData();
  });

  // ── Derived data ─────────────────────────────────────────────────
  const snap = $derived($snapshot);
  const identity = $derived(snap?.identity ?? null);
  const cpuInfo = $derived(snap?.cpu_info ?? null);
  const gpuList = $derived(snap?.gpu_info ?? []);
  const mobo = $derived(snap?.motherboard ?? null);
  const mem = $derived(snap?.memory ?? null);
  const disks = $derived(snap?.disks ?? []);
  const networks = $derived(snap?.networks ?? []);
  const battery = $derived(snap?.battery ?? null);

  // ── Software derived ────────────────────────────────────────────
  const filteredSoftware = $derived.by(() => {
    const q = softwareSearch.toLowerCase().trim();
    let list = installedSoftware;
    if (q) {
      list = list.filter(s =>
        s.name.toLowerCase().includes(q) ||
        (s.publisher?.toLowerCase().includes(q) ?? false) ||
        s.version.toLowerCase().includes(q)
      );
    }
    const col = softwareSortCol;
    const asc = softwareSortAsc;
    return [...list].sort((a, b) => {
      let cmp = 0;
      switch (col) {
        case 'name': cmp = a.name.localeCompare(b.name); break;
        case 'version': cmp = a.version.localeCompare(b.version); break;
        case 'publisher': cmp = (a.publisher ?? '').localeCompare(b.publisher ?? ''); break;
        case 'install_date': cmp = (a.install_date ?? '').localeCompare(b.install_date ?? ''); break;
        case 'size': cmp = (a.size_bytes ?? 0) - (b.size_bytes ?? 0); break;
      }
      return asc ? cmp : -cmp;
    });
  });

  // ── Drivers grouped by device class ─────────────────────────────
  const driversByClass = $derived.by(() => {
    const map = new Map<string, DriverInfo[]>();
    for (const d of loadedDrivers) {
      const cls = d.device_class || 'Other';
      if (!map.has(cls)) map.set(cls, []);
      map.get(cls)!.push(d);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  });

  // ── Services filtered ───────────────────────────────────────────
  const filteredServices = $derived.by(() => {
    const q = servicesSearch.toLowerCase().trim();
    if (!q) return systemServices;
    return systemServices.filter(s =>
      s.name.toLowerCase().includes(q) ||
      s.display_name.toLowerCase().includes(q) ||
      (s.account?.toLowerCase().includes(q) ?? false)
    );
  });

  // ── Instruction sets (reference list) ────────────────────────────
  const knownInstructionSets = [
    'MMX', 'SSE', 'SSE2', 'SSE3', 'SSSE3', 'SSE4.1', 'SSE4.2',
    'AVX', 'AVX2', 'AVX-512', 'FMA3', 'AES-NI', 'SHA',
    'POPCNT', 'LZCNT', 'BMI1', 'BMI2', 'F16C'
  ];

  const supportedSets = $derived(new Set(cpuInfo?.instruction_sets ?? []));

  // All instruction sets (known + any extras)
  const allSets = $derived.by(() => {
    const extra = (cpuInfo?.instruction_sets ?? []).filter(s => !knownInstructionSets.includes(s));
    return [...knownInstructionSets, ...extra];
  });

  // ── Tab definitions ─────────────────────────────────────────────
  const tabs: { key: ProfilerTab; label: string; icon: LucideIcon }[] = [
    { key: 'hardware', label: 'Hardware', icon: Monitor },
    { key: 'software', label: 'Software', icon: Package },
    { key: 'drivers', label: 'Drivers', icon: Puzzle },
    { key: 'services', label: 'Services', icon: Settings },
    { key: 'startup', label: 'Startup', icon: Rocket },
    { key: 'devices', label: 'Devices', icon: Usb },
  ];

  function toggleSoftwareSort(col: typeof softwareSortCol) {
    if (softwareSortCol === col) {
      softwareSortAsc = !softwareSortAsc;
    } else {
      softwareSortCol = col;
      softwareSortAsc = true;
    }
  }

  function sortIndicator(col: string): string {
    if (softwareSortCol !== col) return '';
    return softwareSortAsc ? ' \u25B2' : ' \u25BC';
  }

  function formatScanTime(iso: string | null): string {
    if (!iso) return 'Never';
    const d = new Date(iso);
    return d.toLocaleString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric',
      hour: '2-digit', minute: '2-digit', hour12: false,
    });
  }

  // ── Copy to clipboard ───────────────────────────────────────────
  async function copyProfilerData() {
    if (!snap) return;
    const lines: string[] = [];

    // System
    if (identity) {
      lines.push('=== SYSTEM IDENTITY ===');
      lines.push(`Hostname: ${identity.hostname}`);
      lines.push(`OS: ${identity.os_name} ${identity.os_version}`);
      lines.push(`Architecture: ${identity.os_arch}`);
      lines.push(`Kernel: ${identity.kernel_version}`);
      lines.push(`Machine ID: ${identity.machine_id}`);
      lines.push(`Boot Time: ${identity.boot_time} (${formatUptime(identity.boot_time)})`);
      lines.push(`Local IP: ${identity.local_ip}`);
      lines.push(`Domain: ${identity.domain ?? 'N/A'}`);
      lines.push('');
    }

    // CPU
    if (cpuInfo) {
      lines.push('=== PROCESSOR ===');
      lines.push(`Model: ${cpuInfo.model_name}`);
      lines.push(`Vendor: ${cpuInfo.vendor}`);
      lines.push(`Physical Cores: ${cpuInfo.physical_cores}`);
      lines.push(`Logical Cores: ${cpuInfo.logical_cores}`);
      lines.push(`Base Frequency: ${formatFrequency(cpuInfo.base_frequency_mhz)}`);
      if (cpuInfo.cache_l1 !== null) lines.push(`L1 Cache: ${cpuInfo.cache_l1} KB`);
      if (cpuInfo.cache_l2 !== null) lines.push(`L2 Cache: ${cpuInfo.cache_l2} KB`);
      if (cpuInfo.cache_l3 !== null) lines.push(`L3 Cache: ${cpuInfo.cache_l3} KB`);
      if (cpuInfo.microcode_version) lines.push(`Microcode: ${cpuInfo.microcode_version}`);
      lines.push(`Instruction Sets: ${cpuInfo.instruction_sets.join(', ')}`);
      lines.push('');
    }

    // GPU
    for (let i = 0; i < gpuList.length; i++) {
      const g = gpuList[i];
      lines.push(`=== GPU ${i} ===`);
      lines.push(`Name: ${g.name}`);
      lines.push(`Vendor: ${g.vendor}`);
      lines.push(`Driver: ${g.driver_version}`);
      lines.push(`VRAM: ${formatVramMb(g.vram_total_mb)}`);
      if (g.pcie_gen !== null) lines.push(`PCIe: Gen ${g.pcie_gen} x${g.pcie_width}`);
      if (g.cuda_cores !== null) lines.push(`CUDA Cores: ${g.cuda_cores}`);
      if (g.compute_capability) lines.push(`Compute Capability: ${g.compute_capability}`);
      lines.push('');
    }

    // Motherboard
    if (mobo) {
      lines.push('=== MOTHERBOARD ===');
      lines.push(`Manufacturer: ${mobo.manufacturer}`);
      lines.push(`Model: ${mobo.model}`);
      lines.push(`BIOS Vendor: ${mobo.bios_vendor}`);
      lines.push(`BIOS Version: ${mobo.bios_version}`);
      if (mobo.bios_date) lines.push(`BIOS Date: ${mobo.bios_date}`);
      if (mobo.chipset) lines.push(`Chipset: ${mobo.chipset}`);
      if (mobo.serial_number) lines.push(`Serial: ${mobo.serial_number}`);
      lines.push('');
    }

    // Memory
    if (mem) {
      lines.push('=== MEMORY ===');
      lines.push(`Total: ${formatBytes(mem.total_bytes)}`);
      lines.push(`Used: ${formatBytes(mem.used_bytes)}`);
      lines.push(`Available: ${formatBytes(mem.available_bytes)}`);
      lines.push(`Usage: ${mem.usage_percent.toFixed(1)}%`);
      lines.push(`Swap Total: ${formatBytes(mem.swap_total_bytes)}`);
      lines.push(`Swap Used: ${formatBytes(mem.swap_used_bytes)}`);
      lines.push('');
    }

    // Storage
    if (disks.length > 0) {
      lines.push('=== STORAGE ===');
      for (const d of disks) {
        lines.push(`${d.mount_point} | ${d.disk_type} | ${d.file_system} | Total: ${formatBytes(d.total_bytes)} | Avail: ${formatBytes(d.available_bytes)} | Model: ${d.model ?? 'N/A'}`);
      }
      lines.push('');
    }

    // Network
    if (networks.length > 0) {
      lines.push('=== NETWORK ===');
      for (const n of networks) {
        lines.push(`${n.name} | ${n.interface_type} | ${n.ip_addresses.join(', ') || 'N/A'} | MAC: ${n.mac_address} | Speed: ${n.speed_mbps !== null ? n.speed_mbps + ' Mbps' : 'N/A'} | ${n.is_up ? 'Up' : 'Down'}`);
      }
      lines.push('');
    }

    // Battery
    if (battery) {
      lines.push('=== BATTERY ===');
      lines.push(`State: ${battery.state}`);
      lines.push(`Charge: ${battery.charge_percent.toFixed(1)}%`);
      if (battery.voltage !== null) lines.push(`Voltage: ${battery.voltage.toFixed(2)} V`);
      if (battery.temperature_celsius !== null) lines.push(`Temperature: ${battery.temperature_celsius.toFixed(1)} C`);
      if (battery.time_to_empty_mins !== null) lines.push(`Time to Empty: ${battery.time_to_empty_mins} min`);
      if (battery.cycle_count !== null) lines.push(`Cycle Count: ${battery.cycle_count}`);
      if (battery.health_percent !== null) lines.push(`Health: ${battery.health_percent.toFixed(1)}%`);
      lines.push(`Technology: ${battery.technology}`);
      if (battery.design_capacity_wh !== null) lines.push(`Design Capacity: ${battery.design_capacity_wh.toFixed(1)} Wh`);
      lines.push('');
    }

    // Software
    if (installedSoftware.length > 0) {
      lines.push('=== INSTALLED SOFTWARE ===');
      for (const s of installedSoftware) {
        lines.push(`${s.name} | v${s.version} | ${s.publisher ?? 'N/A'} | ${s.install_date ?? 'N/A'} | ${s.size_bytes ? formatBytes(s.size_bytes) : 'N/A'}`);
      }
      lines.push('');
    }

    try {
      await navigator.clipboard.writeText(lines.join('\n'));
      copyStatus = 'copied';
    } catch {
      copyStatus = 'error';
    }
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => { copyStatus = 'idle'; }, 2500);
  }
</script>

<div class="profiler-view" class:profiler-refreshing={refreshing}>
  {#if !snap}
    <div class="glass-panel animate-in">
      <div class="panel-body" style="text-align: center; padding: 60px; color: var(--text-tertiary);">
        Waiting for hardware data...
      </div>
    </div>
  {:else}
    <!-- Header Controls -->
    <div class="profiler-header animate-in" style="animation-delay: 0ms;">
      <div class="profiler-header-left">
        <h2 class="profiler-heading">Hardware inventory</h2>
        <span class="profiler-sub">{$snapshot?.identity.hostname}</span>
      </div>
      <div class="profiler-header-actions">
        <button
          class="btn"
          class:btn-primary={copyStatus === 'copied'}
          aria-live="polite"
          onclick={copyProfilerData}
        >
          {copyStatus === 'copied' ? 'Copied' : copyStatus === 'error' ? 'Copy failed' : 'Copy Report'}
        </button>
        {#if desktop}
          <button
            class="btn btn-primary"
            onclick={refreshSnapshot}
            disabled={refreshing}
          >
            {refreshing ? 'Refreshing...' : 'Refresh'}
          </button>
        {/if}
      </div>
    </div>

    <!-- Tab Navigation -->
    {#if desktop}
      <div class="profiler-tabs animate-in" style="animation-delay: 50ms;">
        {#each tabs as tab}
          <button
            class="profiler-tab"
            class:active={activeTab === tab.key}
            aria-pressed={activeTab === tab.key}
            onclick={() => activeTab = tab.key}
          >
            <span class="tab-icon"><tab.icon size={15} /></span>
            <span class="tab-label">{tab.label}</span>
            {#if tab.key === 'software'}
              <span class="count-badge">{installedSoftware.length}</span>
            {:else if tab.key === 'drivers'}
              <span class="count-badge">{loadedDrivers.length}</span>
            {:else if tab.key === 'services'}
              <span class="count-badge">{systemServices.length}</span>
            {:else if tab.key === 'startup'}
              <span class="count-badge">{startupEntries.length}</span>
            {:else if tab.key === 'devices'}
              <span class="count-badge">{usbDevices.length + monitors.length + audioEndpoints.length}</span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}

    <!-- ============================================================ -->
    <!-- HARDWARE TAB (Original Content) -->
    <!-- ============================================================ -->
    {#if activeTab === 'hardware'}
      <!-- Two-Column Layout -->
      <div class="profiler-columns">
        <!-- Left Column -->
        <div class="profiler-col-left">
          <!-- System Identity -->
          <div class="animate-in" style="animation-delay: 100ms;">
            <InfoSection title="System Identity">
              {#if identity}
                <InfoRow label="Hostname" value={identity.hostname} mono copyable />
                <InfoRow label="Operating System" value="{identity.os_name} {identity.os_version}" />
                <InfoRow label="Architecture" value={identity.os_arch} mono />
                <InfoRow label="Kernel" value={identity.kernel_version} mono />
                <InfoRow label="Machine ID" value={identity.machine_id} mono copyable />
                <InfoRow label="Boot Time" value="{identity.boot_time} ({formatUptime(identity.boot_time)})" />
                <InfoRow label="Local IP" value={identity.local_ip} mono copyable />
                <InfoRow label="Domain" value={identity.domain} />
              {/if}
            </InfoSection>
          </div>

          <!-- Motherboard -->
          {#if mobo}
            <div class="animate-in" style="animation-delay: 200ms;">
              <InfoSection title="Motherboard">
                <InfoRow label="Manufacturer" value={mobo.manufacturer} />
                <InfoRow label="Model" value={mobo.model} mono />
                <InfoRow label="BIOS Vendor" value={mobo.bios_vendor} />
                <InfoRow label="BIOS Version" value={mobo.bios_version} mono />
                <InfoRow label="BIOS Date" value={mobo.bios_date} />
                <InfoRow label="Chipset" value={mobo.chipset} />
                <InfoRow label="Serial Number" value={mobo.serial_number} mono copyable />
              </InfoSection>
            </div>
          {/if}

          <!-- Memory -->
          <div class="animate-in" style="animation-delay: 300ms;">
            <InfoSection title="Memory">
              {#if mem}
                <InfoRow label="Total Installed" value={formatBytes(mem.total_bytes)} mono />
                <InfoRow label="Used" value={formatBytes(mem.used_bytes)} mono />
                <InfoRow label="Available" value={formatBytes(mem.available_bytes)} mono />
                <InfoRow label="Usage" value="{mem.usage_percent.toFixed(1)}%" mono />
                <InfoRow label="Swap Total" value={formatBytes(mem.swap_total_bytes)} mono />
                <InfoRow label="Swap Used" value={formatBytes(mem.swap_used_bytes)} mono />
                <InfoRow label="Swap Usage" value="{mem.swap_usage_percent.toFixed(1)}%" mono />
              {/if}
            </InfoSection>
          </div>
        </div>

        <!-- Right Column -->
        <div class="profiler-col-right">
          <!-- Processor -->
          <div class="animate-in" style="animation-delay: 400ms;">
            <InfoSection title="Processor">
              {#if cpuInfo}
                <InfoRow label="Model" value={cpuInfo.model_name} />
                <InfoRow label="Vendor" value={cpuInfo.vendor} mono />
                <InfoRow label="Physical Cores" value={cpuInfo.physical_cores} mono />
                <InfoRow label="Logical Cores" value={cpuInfo.logical_cores} mono />
                <InfoRow label="Base Frequency" value={formatFrequency(cpuInfo.base_frequency_mhz)} mono />
                <InfoRow label="L1 Cache" value={cpuInfo.cache_l1 !== null ? `${cpuInfo.cache_l1} KB` : null} mono />
                <InfoRow label="L2 Cache" value={cpuInfo.cache_l2 !== null ? `${cpuInfo.cache_l2} KB` : null} mono />
                <InfoRow label="L3 Cache" value={cpuInfo.cache_l3 !== null ? `${cpuInfo.cache_l3} KB` : null} mono />
                <InfoRow label="Microcode" value={cpuInfo.microcode_version} mono />

                <!-- Instruction Sets -->
                <div class="isa-section">
                  <div class="isa-label">Instruction Sets</div>
                  <div class="isa-badges">
                    {#each allSets as isa, i}
                      <span
                        class="isa-badge isa-badge-stagger"
                        class:supported={supportedSets.has(isa)}
                        class:unsupported={!supportedSets.has(isa)}
                        style="animation-delay: {i * 20}ms; animation-duration: 200ms;"
                      >
                        {isa}
                      </span>
                    {/each}
                  </div>
                </div>
              {/if}
            </InfoSection>
          </div>

          <!-- GPU(s) -->
          {#each gpuList as gpu, i}
            <div class="animate-in" style="animation-delay: {500 + i * 100}ms;">
              <InfoSection title="GPU{gpuList.length > 1 ? ` ${i}` : ''}">
                <InfoRow label="Name" value={gpu.name} />
                <InfoRow label="Vendor" value={gpu.vendor} mono />
                <InfoRow label="Driver Version" value={gpu.driver_version} mono />
                <InfoRow label="VRAM Total" value={formatVramMb(gpu.vram_total_mb)} mono />
                <InfoRow label="PCIe Generation" value={gpu.pcie_gen !== null ? `Gen ${gpu.pcie_gen}` : null} mono />
                <InfoRow label="PCIe Width" value={gpu.pcie_width !== null ? `x${gpu.pcie_width}` : null} mono />
                <InfoRow label="CUDA Cores" value={gpu.cuda_cores} mono />
                <InfoRow label="Compute Capability" value={gpu.compute_capability} mono />
              </InfoSection>
            </div>
          {/each}
        </div>
      </div>

      <!-- Full-width: Storage Table -->
      <div class="animate-in" style="animation-delay: 600ms;">
        <InfoSection title="Storage Devices">
          {#if disks.length > 0}
            <div style="overflow-x: auto;">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>Mount Point</th>
                    <th>Type</th>
                    <th>FS</th>
                    <th>Total</th>
                    <th>Available</th>
                    <th>Model</th>
                  </tr>
                </thead>
                <tbody>
                  {#each disks as disk, i}
                    <tr class="animate-in" style="animation-delay: {640 + i * 30}ms;">
                      <td style="color: var(--text-primary); font-weight: 500;">{disk.mount_point}</td>
                      <td>
                        <span class="tag tag-cyan">{disk.disk_type}</span>
                      </td>
                      <td>{disk.file_system}</td>
                      <td>{formatBytes(disk.total_bytes)}</td>
                      <td>{formatBytes(disk.available_bytes)}</td>
                      <td>{disk.model ?? '\u2014'}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {:else}
            <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">
              No storage devices detected
            </div>
          {/if}
        </InfoSection>
      </div>

      <!-- Full-width: Network Table -->
      <div class="animate-in" style="animation-delay: 700ms;">
        <InfoSection title="Network Interfaces">
          {#if networks.length > 0}
            <div style="overflow-x: auto;">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>Name</th>
                    <th>Type</th>
                    <th>IP Addresses</th>
                    <th>MAC</th>
                    <th>Speed</th>
                    <th>Status</th>
                  </tr>
                </thead>
                <tbody>
                  {#each networks as net, i}
                    <tr class="animate-in" style="animation-delay: {740 + i * 30}ms;">
                      <td style="color: var(--text-primary); font-weight: 500;">{net.name}</td>
                      <td>{net.interface_type}</td>
                      <td>{net.ip_addresses.length > 0 ? net.ip_addresses.join(', ') : '\u2014'}</td>
                      <td style="font-family: var(--font-mono);">{net.mac_address}</td>
                      <td>{net.speed_mbps !== null ? `${net.speed_mbps} Mbps` : '\u2014'}</td>
                      <td>
                        <span class="tag" class:tag-green={net.is_up} class:tag-red={!net.is_up}>
                          {net.is_up ? 'Up' : 'Down'}
                        </span>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {:else}
            <div style="text-align: center; padding: var(--space-4); color: var(--text-tertiary);">
              No network interfaces detected
            </div>
          {/if}
        </InfoSection>
      </div>

      <!-- Battery (Conditional) -->
      {#if battery}
        <div class="animate-in" style="animation-delay: 800ms;">
          <InfoSection title="Battery">
            <InfoRow label="State" value={battery.state} />
            <InfoRow label="Charge" value="{battery.charge_percent.toFixed(1)}%" mono />
            <InfoRow label="Voltage" value={battery.voltage !== null ? `${battery.voltage.toFixed(2)} V` : null} mono />
            <InfoRow label="Temperature" value={battery.temperature_celsius !== null ? `${battery.temperature_celsius.toFixed(1)} C` : null} mono />
            <InfoRow label="Time to Empty" value={battery.time_to_empty_mins !== null ? `${battery.time_to_empty_mins} min` : null} mono />
            <InfoRow label="Cycle Count" value={battery.cycle_count} mono />
            <InfoRow label="Health" value={battery.health_percent !== null ? `${battery.health_percent.toFixed(1)}%` : null} mono />
            <InfoRow label="Technology" value={battery.technology} />
            <InfoRow label="Design Capacity" value={battery.design_capacity_wh !== null ? `${battery.design_capacity_wh.toFixed(1)} Wh` : null} mono />
          </InfoSection>
        </div>
      {/if}

    <!-- ============================================================ -->
    <!-- SOFTWARE TAB -->
    <!-- ============================================================ -->
    {:else if activeTab === 'software'}
      <div class="glass-panel animate-in" style="animation-delay: 100ms;">
        <div class="panel-header">
          <span class="panel-title">
            Installed Software
            <span class="count-badge">{installedSoftware.length}</span>
          </span>
          <div class="panel-header-right">
            <span class="scan-timestamp">Last scan: {formatScanTime(inventoryLastScan)}</span>
            <button class="btn btn-sm" onclick={doRefreshInventory} disabled={inventoryLoading}>
              {inventoryLoading ? 'Scanning...' : 'Rescan'}
            </button>
          </div>
        </div>

        <!-- Search bar -->
        <div class="inventory-toolbar">
          <div class="search-input-wrap">
            <input
              type="text"
              class="search-input"
              placeholder="Search software by name, publisher, or version..."
              bind:value={softwareSearch}
            />
          </div>
          <span class="filter-count">{filteredSoftware.length} of {installedSoftware.length}</span>
        </div>

        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th aria-sort={softwareSortCol === 'name' ? (softwareSortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sortable-th" onclick={() => toggleSoftwareSort('name')}>Name{sortIndicator('name')}</button>
                </th>
                <th aria-sort={softwareSortCol === 'version' ? (softwareSortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sortable-th" onclick={() => toggleSoftwareSort('version')}>Version{sortIndicator('version')}</button>
                </th>
                <th aria-sort={softwareSortCol === 'publisher' ? (softwareSortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sortable-th" onclick={() => toggleSoftwareSort('publisher')}>Publisher{sortIndicator('publisher')}</button>
                </th>
                <th aria-sort={softwareSortCol === 'install_date' ? (softwareSortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sortable-th" onclick={() => toggleSoftwareSort('install_date')}>Install Date{sortIndicator('install_date')}</button>
                </th>
                <th aria-sort={softwareSortCol === 'size' ? (softwareSortAsc ? 'ascending' : 'descending') : undefined}>
                  <button class="sortable-th" onclick={() => toggleSoftwareSort('size')}>Size{sortIndicator('size')}</button>
                </th>
              </tr>
            </thead>
            <tbody>
              {#each filteredSoftware as sw, i}
                <tr class="animate-in" style="animation-delay: {100 + Math.min(i, 15) * 15}ms;">
                  <td style="color: var(--text-primary); font-weight: 500;">{sw.name}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{sw.version}</td>
                  <td>{sw.publisher ?? '\u2014'}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{sw.install_date ?? '\u2014'}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{sw.size_bytes ? formatBytes(sw.size_bytes) : '\u2014'}</td>
                </tr>
              {:else}
                <tr>
                  <td colspan="5" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                    {softwareSearch ? 'No software matches your search.' : 'No installed software detected.'}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

    <!-- ============================================================ -->
    <!-- DRIVERS TAB -->
    <!-- ============================================================ -->
    {:else if activeTab === 'drivers'}
      <div class="glass-panel animate-in" style="animation-delay: 100ms;">
        <div class="panel-header">
          <span class="panel-title">
            Loaded Drivers
            <span class="count-badge">{loadedDrivers.length}</span>
          </span>
          <div class="panel-header-right">
            <span class="scan-timestamp">Grouped by device class</span>
            <button class="btn btn-sm" onclick={doRefreshInventory} disabled={inventoryLoading}>
              {inventoryLoading ? 'Scanning...' : 'Rescan'}
            </button>
          </div>
        </div>

        {#each driversByClass as [deviceClass, drivers], gi}
          <div class="driver-group animate-in" style="animation-delay: {100 + gi * 60}ms;">
            <div class="driver-group-header">
              <span class="driver-group-title">{deviceClass}</span>
              <span class="count-badge count-badge-sm">{drivers.length}</span>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>Name</th>
                    <th>Provider</th>
                    <th>Version</th>
                    <th>Device Name</th>
                    <th>Signed</th>
                  </tr>
                </thead>
                <tbody>
                  {#each drivers as drv, di}
                    <tr class="animate-in" style="animation-delay: {120 + Math.min(di, 15) * 20}ms;">
                      <td style="color: var(--text-primary); font-weight: 500;">{drv.name}</td>
                      <td>{drv.provider}</td>
                      <td style="font-family: var(--font-mono); font-size: var(--text-xs);">{drv.version}</td>
                      <td>{drv.device_name}</td>
                      <td>
                        {#if drv.is_signed}
                          <span class="signed-icon signed-yes" title="Digitally signed{drv.signer ? ` by ${drv.signer}` : ''}">&#x2713;</span>
                        {:else}
                          <span class="signed-icon signed-no" title="Not signed">&#x2717;</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        {:else}
          <div style="text-align: center; padding: 40px; color: var(--text-tertiary);">
            No loaded drivers detected.
          </div>
        {/each}
      </div>

    <!-- ============================================================ -->
    <!-- SERVICES TAB -->
    <!-- ============================================================ -->
    {:else if activeTab === 'services'}
      <div class="glass-panel animate-in" style="animation-delay: 100ms;">
        <div class="panel-header">
          <span class="panel-title">
            System Services
            <span class="count-badge">{systemServices.length}</span>
          </span>
          <div class="panel-header-right">
            <button class="btn btn-sm" onclick={doRefreshInventory} disabled={inventoryLoading}>
              {inventoryLoading ? 'Scanning...' : 'Rescan'}
            </button>
          </div>
        </div>

        <!-- Search bar -->
        <div class="inventory-toolbar">
          <div class="search-input-wrap">
            <input
              type="text"
              class="search-input"
              placeholder="Search services by name, display name, or account..."
              bind:value={servicesSearch}
            />
          </div>
          <span class="filter-count">{filteredServices.length} of {systemServices.length}</span>
        </div>

        <div class="table-wrap table-wrap-tall">
          <table class="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Display Name</th>
                <th>Status</th>
                <th>Start Type</th>
                <th>Account</th>
              </tr>
            </thead>
            <tbody>
              {#each filteredServices as svc, i}
                <tr
                  class="animate-in svc-row"
                  class:svc-running={svc.status === 'Running'}
                  class:svc-stopped={svc.status === 'Stopped'}
                  class:svc-paused={svc.status === 'Paused'}
                  style="animation-delay: {100 + Math.min(i, 15) * 15}ms;"
                >
                  <td style="color: var(--text-primary); font-weight: 500; font-family: var(--font-mono); font-size: var(--text-xs);">{svc.name}</td>
                  <td>{svc.display_name}</td>
                  <td>
                    <span
                      class="tag"
                      class:tag-green={svc.status === 'Running'}
                      class:tag-gray={svc.status === 'Stopped'}
                      class:tag-amber={svc.status === 'Paused'}
                    >
                      {svc.status}
                    </span>
                  </td>
                  <td>
                    <span class="start-type-badge">{svc.start_type}</span>
                  </td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs); color: var(--text-secondary);">
                    {svc.account ?? '\u2014'}
                  </td>
                </tr>
              {:else}
                <tr>
                  <td colspan="5" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                    {servicesSearch ? 'No services match your search.' : 'No system services detected.'}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

    <!-- ============================================================ -->
    <!-- STARTUP TAB -->
    <!-- ============================================================ -->
    {:else if activeTab === 'startup'}
      <div class="glass-panel animate-in" style="animation-delay: 100ms;">
        <div class="panel-header">
          <span class="panel-title">
            Startup Entries
            <span class="count-badge">{startupEntries.length}</span>
          </span>
          <div class="panel-header-right">
            <button class="btn btn-sm" onclick={doRefreshInventory} disabled={inventoryLoading}>
              {inventoryLoading ? 'Scanning...' : 'Rescan'}
            </button>
          </div>
        </div>

        <div class="table-wrap table-wrap-tall">
          <table class="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Command</th>
                <th>Location</th>
                <th>Enabled</th>
                <th>Publisher</th>
              </tr>
            </thead>
            <tbody>
              {#each startupEntries as entry, i}
                <tr class="animate-in" style="animation-delay: {100 + Math.min(i, 15) * 15}ms;">
                  <td style="color: var(--text-primary); font-weight: 500;">{entry.name}</td>
                  <td style="font-family: var(--font-mono); font-size: var(--text-xs); max-width: 300px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{entry.command}</td>
                  <td>{entry.location}</td>
                  <td>
                    {#if entry.enabled}
                      <span class="signed-icon signed-yes" title="Enabled">&#x2713;</span>
                    {:else}
                      <span class="signed-icon signed-no" title="Disabled">&#x2717;</span>
                    {/if}
                  </td>
                  <td>{entry.publisher ?? '\u2014'}</td>
                </tr>
              {:else}
                <tr>
                  <td colspan="5" style="text-align: center; padding: 40px; color: var(--text-tertiary);">
                    No startup entries found
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

    <!-- ============================================================ -->
    <!-- DEVICES TAB -->
    <!-- ============================================================ -->
    {:else if activeTab === 'devices'}
      <!-- USB Devices -->
      <div class="glass-panel animate-in" style="animation-delay: 100ms;">
        <button type="button" class="panel-header collapsible-header" aria-expanded={usbExpanded} onclick={() => usbExpanded = !usbExpanded}>
          <span class="panel-title">
            <span class="collapse-chevron" class:expanded={usbExpanded}>{'\u25B6'}</span>
            USB Devices
            <span class="count-badge">{usbDevices.length}</span>
          </span>
        </button>
        {#if usbExpanded}
          <div class="panel-body">
            {#if usbDevices.length > 0}
              <div class="usb-tree">
                {#each usbDevices as usb, i}
                  <div class="usb-node animate-in" style="animation-delay: {120 + Math.min(i, 15) * 20}ms;">
                    <div class="usb-tree-connector"></div>
                    <div class="usb-device-card">
                      <div class="usb-device-name">
                        {usb.product_name ?? `Device ${usb.vendor_id}:${usb.product_id}`}
                      </div>
                      <div class="usb-device-details">
                        <span class="usb-detail">
                          <span class="detail-label">Vendor:</span>
                          {usb.manufacturer ?? usb.vendor_id}
                        </span>
                        <span class="usb-detail">
                          <span class="detail-label">Product ID:</span>
                          <span style="font-family: var(--font-mono);">{usb.product_id}</span>
                        </span>
                        <span class="usb-detail">
                          <span class="detail-label">Class:</span>
                          <span class="tag tag-cyan">{usb.device_class}</span>
                        </span>
                        {#if usb.speed}
                          <span class="usb-detail">
                            <span class="detail-label">Speed:</span>
                            {usb.speed}
                          </span>
                        {/if}
                        {#if usb.power_draw_ma}
                          <span class="usb-detail">
                            <span class="detail-label">Power:</span>
                            {usb.power_draw_ma} mA
                          </span>
                        {/if}
                      </div>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <div style="text-align: center; padding: 30px; color: var(--text-tertiary);">
                No USB devices detected
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Monitors -->
      <div class="glass-panel animate-in" style="animation-delay: 200ms;">
        <button type="button" class="panel-header collapsible-header" aria-expanded={monitorsExpanded} onclick={() => monitorsExpanded = !monitorsExpanded}>
          <span class="panel-title">
            <span class="collapse-chevron" class:expanded={monitorsExpanded}>{'\u25B6'}</span>
            Monitors
            <span class="count-badge">{monitors.length}</span>
          </span>
        </button>
        {#if monitorsExpanded}
          <div class="panel-body">
            {#if monitors.length > 0}
              <div class="monitor-grid">
                {#each monitors as mon, i}
                  <div class="monitor-card animate-in" style="animation-delay: {220 + i * 60}ms;">
                    <div class="monitor-card-header">
                      <span class="monitor-name">{mon.name}</span>
                      {#if mon.is_primary}
                        <span class="tag tag-cyan">Primary</span>
                      {/if}
                      {#if mon.hdr_support}
                        <span class="tag tag-amber">HDR</span>
                      {/if}
                    </div>
                    <div class="monitor-specs">
                      <div class="monitor-spec">
                        <span class="detail-label">Resolution</span>
                        <span class="monitor-spec-value">{mon.resolution_width} x {mon.resolution_height}</span>
                      </div>
                      <div class="monitor-spec">
                        <span class="detail-label">Refresh Rate</span>
                        <span class="monitor-spec-value">{mon.refresh_rate_hz} Hz</span>
                      </div>
                      <div class="monitor-spec">
                        <span class="detail-label">Connection</span>
                        <span class="monitor-spec-value">{mon.connection_type}</span>
                      </div>
                      {#if mon.manufacturer}
                        <div class="monitor-spec">
                          <span class="detail-label">Manufacturer</span>
                          <span class="monitor-spec-value">{mon.manufacturer}</span>
                        </div>
                      {/if}
                      {#if mon.physical_size_inches}
                        <div class="monitor-spec">
                          <span class="detail-label">Size</span>
                          <span class="monitor-spec-value">{mon.physical_size_inches}"</span>
                        </div>
                      {/if}
                      {#if mon.bit_depth}
                        <div class="monitor-spec">
                          <span class="detail-label">Bit Depth</span>
                          <span class="monitor-spec-value">{mon.bit_depth}-bit</span>
                        </div>
                      {/if}
                      {#if mon.color_space}
                        <div class="monitor-spec">
                          <span class="detail-label">Color Space</span>
                          <span class="monitor-spec-value">{mon.color_space}</span>
                        </div>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <div style="text-align: center; padding: 30px; color: var(--text-tertiary);">
                No monitors detected
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Audio Endpoints -->
      <div class="glass-panel animate-in" style="animation-delay: 300ms;">
        <button type="button" class="panel-header collapsible-header" aria-expanded={audioExpanded} onclick={() => audioExpanded = !audioExpanded}>
          <span class="panel-title">
            <span class="collapse-chevron" class:expanded={audioExpanded}>{'\u25B6'}</span>
            Audio Endpoints
            <span class="count-badge">{audioEndpoints.length}</span>
          </span>
        </button>
        {#if audioExpanded}
          <div class="panel-body">
            {#if audioEndpoints.length > 0}
              <div class="audio-list">
                {#each audioEndpoints as ep, i}
                  <div class="audio-item animate-in" style="animation-delay: {320 + Math.min(i, 15) * 20}ms;">
                    <div class="audio-icon-wrap">
                      {#if ep.device_type === 'Output' || ep.device_type === 'output' || ep.device_type === 'Render'}
                        <Speaker size={16} />
                      {:else}
                        <Mic size={16} />
                      {/if}
                    </div>
                    <div class="audio-info">
                      <div class="audio-name">
                        {ep.name}
                        {#if ep.is_default}
                          <span class="tag tag-cyan">Default</span>
                        {/if}
                        {#if ep.is_active}
                          <span class="tag tag-green">Active</span>
                        {/if}
                      </div>
                      <div class="audio-details">
                        <span class="audio-detail">{ep.device_type}</span>
                        {#if ep.sample_rate}
                          <span class="audio-detail">{ep.sample_rate / 1000} kHz</span>
                        {/if}
                        {#if ep.bit_depth}
                          <span class="audio-detail">{ep.bit_depth}-bit</span>
                        {/if}
                        {#if ep.channels}
                          <span class="audio-detail">{ep.channels}ch</span>
                        {/if}
                        {#if ep.driver}
                          <span class="audio-detail">{ep.driver}</span>
                        {/if}
                      </div>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <div style="text-align: center; padding: 30px; color: var(--text-tertiary);">
                No audio endpoints detected
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .profiler-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: relative;
    z-index: 1;
  }

  /* ── Header ───────────────────────────────────────────────────── */
  .profiler-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .profiler-header-left {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .profiler-heading {
    font: 600 var(--text-lg)/1.2 var(--font-display);
  }

  .profiler-view :global(.info-section-title) {
    color: var(--text-primary);
    font: 600 var(--text-md)/1.4 var(--font-display);
    text-transform: none;
    letter-spacing: 0;
  }

  .profiler-view :global(.info-section::before) { display: none; }
  .profiler-view :global(.info-value) {
    flex-shrink: 1;
    text-align: right;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .profiler-sub {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .profiler-header-actions {
    display: flex;
    gap: var(--space-2);
  }

  /* ── Tab Navigation ────────────────────────────────────────────── */
  .profiler-tabs {
    display: flex;
    gap: 2px;
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: 3px;
    overflow-x: auto;
  }

  .profiler-tab {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 8px 16px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    border-radius: var(--radius-md);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    white-space: nowrap;
  }

  .profiler-tab:hover {
    color: var(--text-primary);
    background: rgba(255, 255, 255, 0.05);
  }

  .profiler-tab.active {
    color: var(--cyan);
    background: rgba(0, 255, 213, 0.08);
    box-shadow: 0 0 12px rgba(0, 255, 213, 0.1);
  }

  .tab-icon {
    font-size: 14px;
    line-height: 1;
  }

  .tab-label {
    line-height: 1;
  }

  /* ── Two-Column Layout ────────────────────────────────────────── */
  .profiler-columns {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-4);
  }

  .profiler-col-left,
  .profiler-col-right {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  /* ── Instruction Set Badges ───────────────────────────────────── */
  .isa-section {
    margin-top: var(--space-4);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .isa-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
    margin-bottom: var(--space-2);
  }

  .isa-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .isa-badge {
    padding: 3px 10px;
    border-radius: var(--radius-full);
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    transition: all var(--duration-fast) var(--ease-smooth);
  }

  .isa-badge.supported {
    background: rgba(131, 238, 213, 0.15);
    color: var(--cyan);
    border: 1px solid rgba(131, 238, 213, 0.2);
  }

  .isa-badge.unsupported {
    background: rgba(255, 255, 255, 0.03);
    color: var(--text-disabled);
    border: 1px solid transparent;
  }

  /* ── ISA Badge Stagger Animation ─────────────────────────────── */
  .isa-badge-stagger {
    animation-name: isa-fade-in;
    animation-fill-mode: both;
    animation-timing-function: var(--ease-smooth, ease);
  }

  @keyframes isa-fade-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  /* ── Refresh Pulse Animation ───────────────────────────────────── */
  .profiler-refreshing :global(.glass-panel),
  .profiler-refreshing :global(.info-section) {
    animation: refresh-pulse 0.4s ease-in-out;
  }

  @keyframes refresh-pulse {
    0% { opacity: 1; }
    50% { opacity: 0.6; }
    100% { opacity: 1; }
  }

  /* ── Panel Header ──────────────────────────────────────────────── */
  .panel-header-right {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-left: auto;
  }

  .scan-timestamp {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  .btn-sm {
    padding: 4px 12px;
    font-size: var(--text-xs);
  }

  /* ── Inventory Toolbar ─────────────────────────────────────────── */
  .inventory-toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4) var(--space-3);
  }

  .search-input-wrap {
    flex: 1;
  }

  .search-input {
    width: 100%;
    padding: 8px 14px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .search-input::placeholder {
    color: var(--text-disabled);
  }

  .search-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 8px rgba(0, 255, 213, 0.15);
  }

  .filter-count {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  /* ── Table Wrap ────────────────────────────────────────────────── */
  .table-wrap {
    overflow-x: auto;
    overflow-y: auto;
    max-height: 500px;
  }

  .table-wrap-tall {
    max-height: 600px;
  }

  .sortable-th {
    color: inherit;
    font: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
    background: none;
    border: 0;
    cursor: pointer;
    user-select: none;
    white-space: nowrap;
    transition: color var(--duration-fast) var(--ease-smooth);
  }

  .sortable-th:hover {
    color: var(--cyan);
  }

  /* ── Driver Groups ─────────────────────────────────────────────── */
  .driver-group {
    border-top: 1px solid var(--border-subtle);
  }

  .driver-group:first-child {
    border-top: none;
  }

  .driver-group-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    background: rgba(0, 255, 213, 0.03);
  }

  .driver-group-title {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--cyan);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .count-badge-sm {
    font-size: 9px;
    padding: 1px 6px;
  }

  .signed-icon {
    font-size: 16px;
    font-weight: 700;
  }

  .signed-yes {
    color: #00ffd5;
  }

  .signed-no {
    color: var(--red, #ef4444);
  }

  /* ── Services ──────────────────────────────────────────────────── */
  .svc-row {
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .svc-running {
    border-left: 3px solid rgba(34, 197, 94, 0.5);
  }

  .svc-stopped {
    border-left: 3px solid rgba(156, 163, 175, 0.3);
  }

  .svc-paused {
    border-left: 3px solid rgba(245, 158, 11, 0.5);
  }

  .tag-gray {
    background: rgba(156, 163, 175, 0.15);
    color: #9ca3af;
    border: 1px solid rgba(156, 163, 175, 0.2);
  }

  .tag-amber {
    background: rgba(245, 158, 11, 0.15);
    color: #f59e0b;
    border: 1px solid rgba(245, 158, 11, 0.2);
  }

  .start-type-badge {
    display: inline-block;
    padding: 2px 8px;
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    border-radius: var(--radius-full);
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
    text-transform: capitalize;
  }

  /* ── Collapsible Headers ───────────────────────────────────────── */
  .collapsible-header {
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--border-subtle);
    color: inherit;
    background: transparent;
    cursor: pointer;
    user-select: none;
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .collapsible-header:hover {
    background: rgba(255, 255, 255, 0.02);
  }

  .collapse-chevron {
    display: inline-block;
    font-size: 10px;
    color: var(--text-tertiary);
    transition: transform var(--duration-fast) var(--ease-smooth);
    margin-right: var(--space-1);
  }

  .collapse-chevron.expanded {
    transform: rotate(90deg);
  }

  .panel-body {
    padding: var(--space-3) var(--space-4);
  }

  /* ── USB Tree ──────────────────────────────────────────────────── */
  .usb-tree {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-left: var(--space-2);
  }

  .usb-node {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
  }

  .usb-tree-connector {
    width: 20px;
    min-height: 30px;
    border-left: 2px solid rgba(0, 255, 213, 0.2);
    border-bottom: 2px solid rgba(0, 255, 213, 0.2);
    border-bottom-left-radius: 6px;
    margin-top: 4px;
    flex-shrink: 0;
  }

  .usb-device-card {
    flex: 1;
    padding: var(--space-2) var(--space-3);
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .usb-device-card:hover {
    border-color: rgba(0, 255, 213, 0.3);
  }

  .usb-device-name {
    font-weight: 600;
    color: var(--text-primary);
    margin-bottom: var(--space-1);
    font-size: var(--text-sm);
  }

  .usb-device-details {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
    font-size: var(--text-xs);
    color: var(--text-secondary);
  }

  .usb-detail {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .detail-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-weight: 600;
  }

  /* ── Monitor Grid ──────────────────────────────────────────────── */
  .monitor-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: var(--space-3);
  }

  .monitor-card {
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: var(--space-4);
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .monitor-card:hover {
    border-color: rgba(0, 255, 213, 0.3);
  }

  .monitor-card-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
    flex-wrap: wrap;
  }

  .monitor-name {
    font-weight: 700;
    color: var(--text-primary);
    font-size: var(--text-md);
    flex: 1;
    min-width: 0;
  }

  .monitor-specs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-2);
  }

  .monitor-spec {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .monitor-spec-value {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-primary);
  }

  /* ── Audio List ────────────────────────────────────────────────── */
  .audio-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .audio-item {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .audio-item:hover {
    background: rgba(255, 255, 255, 0.03);
  }

  .audio-icon-wrap {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 255, 213, 0.08);
    border-radius: var(--radius-md);
    flex-shrink: 0;
  }

  .audio-info {
    flex: 1;
    min-width: 0;
  }

  .audio-name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-weight: 600;
    color: var(--text-primary);
    font-size: var(--text-sm);
    flex-wrap: wrap;
  }

  .audio-details {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: 2px;
  }

  .audio-detail {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    padding: 1px 6px;
    background: rgba(255, 255, 255, 0.04);
    border-radius: var(--radius-sm);
  }

  /* ── Responsive ───────────────────────────────────────────────── */
  @media (max-width: 1200px) {
    .profiler-columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (max-width: 1023px) {
    .profiler-header, .profiler-header-actions { flex-wrap: wrap; }

    .monitor-specs {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 640px) {
    .profiler-tabs {
      flex-wrap: nowrap;
    }

    .profiler-tab {
      padding: 6px 10px;
      font-size: 11px;
    }

    .tab-icon {
      display: none;
    }

    .inventory-toolbar {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
