<script lang="ts">
  import { snapshot } from '$stores/telemetry';
  import {
    formatBytes, formatFrequency, formatTemp, formatUptime, formatVramMb
  } from '$lib/utils/format';
  import { onDestroy } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';

  // Each device has its own expansion state, including multiple GPUs or disks.
  let collapsed = $state<Record<string, boolean>>({});
  let copyNotice = $state<{ key: string; success: boolean } | null>(null);
  let copyTimer: ReturnType<typeof setTimeout>;

  async function copySection(key: string, title: string, rows: [string, string][]) {
    const text = `=== ${title} ===\n` +
      rows.map(([k, v]) => `${k}: ${v}`).join('\n');
    try {
      await navigator.clipboard.writeText(text);
      copyNotice = { key, success: true };
    } catch {
      copyNotice = { key, success: false };
    }
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => { copyNotice = null; }, 2500);
  }

  onDestroy(() => clearTimeout(copyTimer));

  // System summary rows
  const systemRows = $derived.by((): [string, string][] => {
    if (!$snapshot) return [];
    const s = $snapshot;
    return [
      ['Hostname', s.identity.hostname],
      ['Operating System', `${s.identity.os_name} ${s.identity.os_version}`],
      ['Architecture', s.identity.os_arch],
      ['Kernel', s.identity.kernel_version],
      ['Machine ID', s.identity.machine_id],
      ['Domain', s.identity.domain ?? '\u2014'],
      ['Boot Time', `${s.identity.boot_time} (${formatUptime(s.identity.boot_time)} ago)`],
      ['Local IP', s.identity.local_ip],
      ['Uptime', formatUptime(s.identity.boot_time)],
      ['GhostOps Version', 'v1.0.0'],
    ];
  });

  // CPU rows
  const cpuRows = $derived.by((): [string, string][] => {
    if (!$snapshot) return [];
    const c = $snapshot.cpu_info;
    const rows: [string, string][] = [
      ['Model', c.model_name],
      ['Vendor', c.vendor],
      ['Architecture', c.architecture],
      ['Physical Cores', String(c.physical_cores)],
      ['Logical Cores', String(c.logical_cores)],
      ['Base Frequency', formatFrequency(c.base_frequency_mhz)],
    ];
    if (c.cache_l1 !== null) rows.push(['L1 Cache', `${c.cache_l1} KB`]);
    if (c.cache_l2 !== null) rows.push(['L2 Cache', `${c.cache_l2} KB`]);
    if (c.cache_l3 !== null) rows.push(['L3 Cache', `${c.cache_l3} KB`]);
    if (c.microcode_version) rows.push(['Microcode Version', c.microcode_version]);
    return rows;
  });

  // GPU rows (per GPU)
  const gpuList = $derived($snapshot?.gpu_info ?? []);

  function gpuRows(idx: number): [string, string][] {
    const g = $snapshot?.gpu_info[idx];
    if (!g) return [];
    const rows: [string, string][] = [
      ['Name', g.name],
      ['Vendor', g.vendor],
      ['Driver Version', g.driver_version],
      ['VRAM Total', formatVramMb(g.vram_total_mb)],
    ];
    if (g.pcie_gen !== null) rows.push(['PCIe Generation', `Gen ${g.pcie_gen}`]);
    if (g.pcie_width !== null) rows.push(['PCIe Width', `x${g.pcie_width}`]);
    if (g.cuda_cores !== null) rows.push(['CUDA Cores', String(g.cuda_cores)]);
    if (g.compute_capability) rows.push(['Compute Capability', g.compute_capability]);
    return rows;
  }

  // Motherboard rows
  const moboRows = $derived.by((): [string, string][] => {
    const m = $snapshot?.motherboard;
    if (!m) return [];
    const rows: [string, string][] = [
      ['Manufacturer', m.manufacturer],
      ['Model', m.model],
      ['BIOS Vendor', m.bios_vendor],
      ['BIOS Version', m.bios_version],
    ];
    if (m.bios_date) rows.push(['BIOS Date', m.bios_date]);
    if (m.chipset) rows.push(['Chipset', m.chipset]);
    if (m.serial_number) rows.push(['Serial Number', m.serial_number]);
    return rows;
  });

  // Memory rows
  const memRows = $derived.by((): [string, string][] => {
    if (!$snapshot) return [];
    const m = $snapshot.memory;
    return [
      ['Total Installed', formatBytes(m.total_bytes)],
      ['Used', formatBytes(m.used_bytes)],
      ['Available', formatBytes(m.available_bytes)],
      ['Usage', `${m.usage_percent.toFixed(1)}%`],
      ['Swap Total', formatBytes(m.swap_total_bytes)],
      ['Swap Used', formatBytes(m.swap_used_bytes)],
      ['Swap Usage', `${m.swap_usage_percent.toFixed(1)}%`],
    ];
  });

  // Storage rows (per disk)
  const diskList = $derived($snapshot?.disks ?? []);

  function diskRows(idx: number): [string, string][] {
    const d = $snapshot?.disks[idx];
    if (!d) return [];
    const metrics = $snapshot?.disk_metrics.find(m => m.disk_name === d.name);
    const used = d.total_bytes - d.available_bytes;
    const usagePct = d.total_bytes > 0 ? ((used / d.total_bytes) * 100).toFixed(1) : '0';
    const rows: [string, string][] = [
      ['Device', d.model || d.name],
      ['Type', d.disk_type],
      ['File System', d.file_system],
      ['Mount Point', d.mount_point],
      ['Capacity', formatBytes(d.total_bytes)],
      ['Used', `${formatBytes(used)} (${usagePct}%)`],
      ['Available', formatBytes(d.available_bytes)],
      ['Removable', d.is_removable ? 'Yes' : 'No'],
    ];
    if (d.serial_number) rows.push(['Serial Number', d.serial_number]);
    if (metrics) {
      if (metrics.temperature_celsius !== null) rows.push(['Temperature', formatTemp(metrics.temperature_celsius)]);
      rows.push(['S.M.A.R.T. Status', metrics.smart_status ?? 'Unknown']);
    }
    return rows;
  }

  // Network rows (per interface)
  const netList = $derived($snapshot?.networks ?? []);

  function netRows(idx: number): [string, string][] {
    const n = $snapshot?.networks[idx];
    if (!n) return [];
    const rows: [string, string][] = [
      ['Name', n.name],
      ['Type', n.interface_type],
      ['MAC Address', n.mac_address],
      ['IP Addresses', n.ip_addresses.length > 0 ? n.ip_addresses.join(', ') : '\u2014'],
      ['Status', n.is_up ? 'Connected' : 'Disconnected'],
    ];
    if (n.speed_mbps !== null) rows.push(['Link Speed', `${n.speed_mbps} Mbps`]);
    return rows;
  }

  // Battery rows
  const batteryRows = $derived.by((): [string, string][] => {
    const b = $snapshot?.battery;
    if (!b) return [];
    const rows: [string, string][] = [
      ['State', b.state],
      ['Charge', `${b.charge_percent.toFixed(1)}%`],
      ['Technology', b.technology],
    ];
    if (b.voltage !== null) rows.push(['Voltage', `${b.voltage.toFixed(2)} V`]);
    if (b.temperature_celsius !== null) rows.push(['Temperature', formatTemp(b.temperature_celsius)]);
    if (b.time_to_empty_mins !== null) rows.push(['Time to Empty', `${b.time_to_empty_mins} min`]);
    if (b.time_to_full_mins !== null) rows.push(['Time to Full', `${b.time_to_full_mins} min`]);
    if (b.cycle_count !== null) rows.push(['Cycle Count', String(b.cycle_count)]);
    if (b.health_percent !== null) rows.push(['Health', `${b.health_percent.toFixed(1)}%`]);
    if (b.design_capacity_wh !== null) rows.push(['Design Capacity', `${b.design_capacity_wh.toFixed(1)} Wh`]);
    if (b.full_charge_capacity_wh !== null) rows.push(['Full Charge Capacity', `${b.full_charge_capacity_wh.toFixed(1)} Wh`]);
    return rows;
  });

  // All known instruction sets for reference
  const allInstructionSets = [
    'MMX', 'SSE', 'SSE2', 'SSE3', 'SSSE3', 'SSE4.1', 'SSE4.2',
    'AVX', 'AVX2', 'AVX-512', 'FMA3', 'AES-NI', 'SHA',
    'POPCNT', 'LZCNT', 'BMI1', 'BMI2', 'F16C'
  ];

  const supportedSets = $derived(new Set($snapshot?.cpu_info.instruction_sets ?? []));
</script>

{#snippet section(key: string, title: string, rows: [string, string][], tag?: string)}
  <section class="glass-panel">
    <div class="panel-header">
      <button class="panel-title section-toggle" aria-expanded={!collapsed[key]} onclick={() => collapsed[key] = !collapsed[key]}>
        <ChevronDown size={16} aria-hidden="true" />
        <span>{title}</span>
        {#if tag}
          <span class="tag" class:tag-green={tag === 'Connected'} class:tag-gray={tag === 'Disconnected'} class:tag-cyan={tag !== 'Connected' && tag !== 'Disconnected'}>
            {tag}
          </span>
        {/if}
      </button>
      <button class="btn btn-ghost" aria-label="Copy {title}" onclick={() => copySection(key, title, rows)}>
        {#if copyNotice?.key === key && copyNotice.success}
          <Check size={14} />
        {:else}
          <Copy size={14} />
        {/if}
        <span aria-live="polite">{copyNotice?.key !== key ? 'Copy' : copyNotice.success ? 'Copied' : 'Copy failed'}</span>
      </button>
    </div>
    {#if !collapsed[key]}
      <div class="panel-body">
        <table class="kv-table" aria-label={title}>
          <tbody>
            {#each rows as [label, val]}
              <tr>
                <td>{label}</td>
                <td>{val}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if key === 'cpu'}
          <h3>Instruction Sets</h3>
          <div class="instruction-badges">
            {#each allInstructionSets as isa}
              <span class="instruction-badge" class:supported={supportedSets.has(isa)} class:unsupported={!supportedSets.has(isa)}>{isa}</span>
            {/each}
            {#each ($snapshot?.cpu_info.instruction_sets ?? []).filter(s => !allInstructionSets.includes(s)) as extra}
              <span class="instruction-badge supported">{extra}</span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </section>
{/snippet}

<div class="hardware-view">
  {#if !$snapshot}
    <div class="glass-panel animate-in">
      <div class="panel-body" style="text-align: center; padding: 60px; color: var(--text-tertiary);">
        Waiting for hardware data...
      </div>
    </div>
  {:else}
    {@render section('system', 'System Summary', systemRows)}
    {@render section('cpu', 'Processor (CPU)', cpuRows)}
    {#each gpuList as gpu, i}
      {@render section(`gpu-${i}`, gpuList.length > 1 ? `Graphics (GPU ${i})` : 'Graphics (GPU)', gpuRows(i))}
    {/each}
    {#if $snapshot.motherboard}
      {@render section('motherboard', 'Motherboard', moboRows)}
    {/if}
    {@render section('memory', 'Memory', memRows)}
    {#each diskList as disk, i}
      {@render section(`disk-${disk.mount_point}`, `Storage · ${disk.model || disk.name}`, diskRows(i), disk.disk_type)}
    {/each}
    {#each netList as iface, i}
      {@render section(`network-${iface.name}`, `Network · ${iface.name}`, netRows(i), iface.is_up ? 'Connected' : 'Disconnected')}
    {/each}
    {#if $snapshot.battery}
      {@render section('battery', 'Battery', batteryRows)}
    {/if}
  {/if}
</div>

<style>
  .section-toggle {
    flex: 1;
    min-width: 0;
    flex-wrap: wrap;
    text-align: left;
    cursor: pointer;
    border: 0;
    background: none;
    overflow-wrap: anywhere;
    padding-block: var(--space-2);
  }
  .section-toggle::before { display: none; }
  .section-toggle[aria-expanded="false"] :global(svg) { transform: rotate(-90deg); }
  .section-toggle:hover { color: var(--cyan); }
  .kv-table td { white-space: normal; overflow-wrap: anywhere; }
  .kv-table td:first-child { width: clamp(100px, 26%, 260px); }
  .panel-header { gap: var(--space-2); padding-block: var(--space-2); }
  h3 {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    margin: var(--space-4) 0 var(--space-2);
  }
  .hardware-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    position: relative;
    z-index: 1;
  }
</style>
