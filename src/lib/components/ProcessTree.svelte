<script lang="ts">
  import type { ProcessNode } from '$types/ghost';

  interface Props {
    nodes: ProcessNode[];
    sortBy?: 'cpu' | 'memory' | 'name' | 'pid';
    filterText?: string;
  }

  let { nodes, sortBy = 'cpu', filterText = '' }: Props = $props();

  // Expanded state for tree nodes
  let expandedPids = $state<Set<number>>(new Set());

  function toggleExpand(pid: number) {
    const next = new Set(expandedPids);
    if (next.has(pid)) {
      next.delete(pid);
    } else {
      next.add(pid);
    }
    expandedPids = next;
  }

  function expandAll() {
    const all = new Set<number>();
    function walk(nodes: ProcessNode[]) {
      for (const n of nodes) {
        if (n.children.length > 0) all.add(n.process.pid);
        walk(n.children);
      }
    }
    walk(nodes);
    expandedPids = all;
  }

  function collapseAll() {
    expandedPids = new Set();
  }

  // Sort nodes recursively
  function sortNodes(list: ProcessNode[]): ProcessNode[] {
    const sorted = [...list].sort((a, b) => {
      switch (sortBy) {
        case 'cpu': return b.aggregate_cpu - a.aggregate_cpu;
        case 'memory': return Number(b.aggregate_memory) - Number(a.aggregate_memory);
        case 'name': return a.process.name.localeCompare(b.process.name);
        case 'pid': return a.process.pid - b.process.pid;
        default: return 0;
      }
    });
    return sorted.map(n => ({
      ...n,
      children: sortNodes(n.children),
    }));
  }

  // Filter nodes recursively (keep node if it or any descendant matches)
  function filterNodes(list: ProcessNode[], query: string): ProcessNode[] {
    if (!query) return list;
    const lower = query.toLowerCase();
    return list.reduce<ProcessNode[]>((acc, node) => {
      const childMatches = filterNodes(node.children, query);
      const selfMatch = node.process.name.toLowerCase().includes(lower)
        || String(node.process.pid).includes(lower);
      if (selfMatch || childMatches.length > 0) {
        acc.push({ ...node, children: childMatches });
      }
      return acc;
    }, []);
  }

  const processed = $derived.by(() => {
    const filtered = filterNodes(nodes, filterText);
    return sortNodes(filtered);
  });

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} MB`;
    return `${(bytes / 1073741824).toFixed(2)} GB`;
  }
</script>

<div class="process-tree">
  <div class="tree-toolbar">
    <button class="tree-btn" onclick={expandAll} title="Expand all">Expand All</button>
    <button class="tree-btn" onclick={collapseAll} title="Collapse all">Collapse All</button>
    <span class="tree-count">{nodes.length} root processes</span>
  </div>

  <div class="tree-content">
    {#each processed as node (node.process.pid)}
      {@render treeNode(node)}
    {:else}
      <div class="tree-empty">No processes match the filter.</div>
    {/each}
  </div>
</div>

{#snippet treeNode(node: ProcessNode)}
  <div class="tree-row" style="padding-left: {node.depth * 20 + 8}px;">
    <button
      class="tree-toggle"
      class:has-children={node.children.length > 0}
      class:expanded={expandedPids.has(node.process.pid)}
      onclick={() => toggleExpand(node.process.pid)}
      disabled={node.children.length === 0}
    >
      {#if node.children.length > 0}
        <span class="toggle-icon">{expandedPids.has(node.process.pid) ? '\u25BE' : '\u25B8'}</span>
      {:else}
        <span class="toggle-icon dot">{'\u00B7'}</span>
      {/if}
    </button>

    <span class="tree-pid">{node.process.pid}</span>
    <span class="tree-name" title={node.process.name}>{node.process.name}</span>
    <span class="tree-cpu" class:high={node.process.cpu_usage > 50}>
      {node.process.cpu_usage.toFixed(1)}%
    </span>
    <span class="tree-mem">{formatBytes(node.process.memory_bytes)}</span>

    {#if node.children.length > 0}
      <span class="tree-aggregate" title="Aggregate (self + children)">
        {'\u03A3'} {node.aggregate_cpu.toFixed(1)}% / {formatBytes(node.aggregate_memory)}
      </span>
    {/if}
  </div>

  {#if expandedPids.has(node.process.pid)}
    {#each node.children as child (child.process.pid)}
      {@render treeNode(child)}
    {/each}
  {/if}
{/snippet}

<style>
  .process-tree {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .tree-toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--border-subtle);
  }

  .tree-btn {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    padding: 2px 8px;
    border: 1px solid var(--border-default);
    border-radius: var(--radius-sm);
    background: rgba(255, 255, 255, 0.03);
    color: var(--text-secondary);
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .tree-btn:hover {
    border-color: var(--cyan);
    color: var(--cyan);
  }

  .tree-count {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .tree-content {
    max-height: 600px;
    overflow-y: auto;
  }

  .tree-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 3px 0;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    border-bottom: 1px solid rgba(255, 255, 255, 0.02);
    transition: background-color 0.1s ease;
  }

  .tree-row:hover {
    background: rgba(131, 238, 213, 0.03);
  }

  .tree-toggle {
    width: 18px;
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: none;
    border: none;
    color: var(--text-tertiary);
    cursor: pointer;
    padding: 0;
    flex-shrink: 0;
  }

  .tree-toggle.has-children {
    color: var(--cyan);
  }

  .tree-toggle:disabled {
    cursor: default;
  }

  .toggle-icon {
    font-size: 12px;
    transition: transform 0.15s ease;
  }

  .toggle-icon.dot {
    color: var(--text-tertiary);
    opacity: 0.4;
  }

  .tree-pid {
    width: 56px;
    flex-shrink: 0;
    color: var(--text-tertiary);
    text-align: right;
  }

  .tree-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-primary);
    font-weight: 500;
  }

  .tree-cpu {
    width: 52px;
    flex-shrink: 0;
    text-align: right;
    color: var(--cyan);
  }

  .tree-cpu.high {
    color: var(--red);
    font-weight: 700;
  }

  .tree-mem {
    width: 72px;
    flex-shrink: 0;
    text-align: right;
    color: var(--text-secondary);
  }

  .tree-aggregate {
    font-size: 10px;
    color: var(--text-tertiary);
    padding: 1px 6px;
    background: rgba(131, 238, 213, 0.06);
    border-radius: var(--radius-sm);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .tree-empty {
    padding: var(--space-6);
    text-align: center;
    color: var(--text-tertiary);
    font-size: var(--text-sm);
  }
</style>
