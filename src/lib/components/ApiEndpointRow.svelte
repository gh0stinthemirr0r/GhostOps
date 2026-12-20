<script lang="ts">
  interface Props {
    method: 'GET' | 'POST' | 'DELETE' | 'WS';
    path: string;
    description: string;
    expandable?: boolean;
    apiPort?: number;
    authToken?: string | null;
  }

  let {
    method,
    path,
    description,
    expandable = true,
    apiPort = 7700,
    authToken = null
  }: Props = $props();

  let isExpanded = $state(false);
  let isLoading = $state(false);
  let responseBody = $state<string | null>(null);
  let responseStatus = $state<number | null>(null);
  let responseTime = $state<number | null>(null);
  let copied = $state(false);

  const methodClass = $derived(method.toLowerCase());

  const tryLabel = $derived(method === 'WS' ? 'CONNECT' : '\u25B6 TRY');

  const baseUrl = $derived(`http://localhost:${apiPort}`);

  async function handleTry() {
    if (method === 'WS') {
      // For WebSocket, show connection info
      responseBody = JSON.stringify({
        info: 'WebSocket endpoint',
        url: `ws://localhost:${apiPort}${path}`,
        note: 'Use a WebSocket client to connect'
      }, null, 2);
      responseStatus = null;
      responseTime = null;
      isExpanded = true;
      return;
    }

    isLoading = true;
    responseBody = null;
    responseStatus = null;
    responseTime = null;
    isExpanded = true;

    const startTime = performance.now();

    try {
      const headers: Record<string, string> = {
        'Content-Type': 'application/json'
      };

      if (authToken) {
        headers['Authorization'] = `Bearer ${authToken}`;
      }

      const response = await fetch(`${baseUrl}${path}`, {
        method: method,
        headers
      });

      const elapsed = performance.now() - startTime;
      responseTime = Math.round(elapsed);
      responseStatus = response.status;

      const text = await response.text();
      try {
        const json = JSON.parse(text);
        responseBody = JSON.stringify(json, null, 2);
      } catch {
        responseBody = text;
      }
    } catch (err) {
      const elapsed = performance.now() - startTime;
      responseTime = Math.round(elapsed);
      responseStatus = 0;
      responseBody = JSON.stringify({
        error: 'Request failed',
        message: err instanceof Error ? err.message : 'Unknown error',
        hint: `Ensure GhostOps API is running on port ${apiPort}`
      }, null, 2);
    } finally {
      isLoading = false;
    }
  }

  async function copyResponse() {
    if (!responseBody) return;
    try {
      await navigator.clipboard.writeText(responseBody);
      copied = true;
      setTimeout(() => { copied = false; }, 2000);
    } catch {
      // Clipboard not available
    }
  }

  function statusColor(code: number | null): string {
    if (code === null) return 'var(--text-tertiary)';
    if (code >= 200 && code < 300) return 'var(--green)';
    if (code >= 400 && code < 500) return 'var(--amber)';
    if (code >= 500) return 'var(--red)';
    if (code === 0) return 'var(--red)';
    return 'var(--text-secondary)';
  }
</script>

<div class="endpoint-row" class:expanded={isExpanded}>
  <!-- Endpoint Header -->
  <div class="endpoint-header">
    <span class="method-badge {methodClass}">{method}</span>
    <span class="endpoint-path">{path}</span>
    <span class="endpoint-desc">{description}</span>
    {#if expandable}
      <button
        class="btn try-btn"
        onclick={handleTry}
        disabled={isLoading}
        aria-label="{method === 'WS' ? 'Connect to' : 'Try'} {path}"
      >
        {#if isLoading}
          <span class="spinner"></span>
          Loading...
        {:else}
          {tryLabel}
        {/if}
      </button>
    {/if}
  </div>

  <!-- Response Area -->
  {#if isExpanded && (responseBody !== null)}
    <div class="response-area">
      <div class="response-header">
        <span class="response-label">Response</span>
        {#if responseStatus !== null}
          <span class="status-code" style="color: {statusColor(responseStatus)};">
            {responseStatus === 0 ? 'ERR' : responseStatus}
          </span>
        {/if}
        {#if responseTime !== null}
          <span class="response-timing">{responseTime}ms</span>
        {/if}
        <button class="btn btn-ghost copy-btn" onclick={copyResponse} aria-label="Copy JSON response">
          {copied ? '\u2713 Copied' : '\u{1F4CB} Copy'}
        </button>
      </div>
      <pre class="response-body">{responseBody}</pre>
    </div>
  {/if}
</div>

<style>
  .endpoint-row {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background: rgba(255, 255, 255, 0.01);
    overflow: hidden;
    margin-bottom: var(--space-2);
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .endpoint-row:hover {
    border-color: rgba(255, 255, 255, 0.1);
  }

  .endpoint-row.expanded {
    border-color: rgba(131, 238, 213, 0.15);
  }

  .endpoint-header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
  }

  .method-badge {
    padding: 2px 8px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 700;
    font-family: var(--font-mono);
    text-transform: uppercase;
    flex-shrink: 0;
    min-width: 52px;
    text-align: center;
  }

  .method-badge.get {
    background: rgba(16, 185, 129, 0.15);
    color: var(--green);
  }

  .method-badge.post {
    background: rgba(59, 130, 246, 0.15);
    color: var(--blue);
  }

  .method-badge.delete {
    background: rgba(239, 68, 68, 0.15);
    color: var(--red);
  }

  .method-badge.ws {
    background: rgba(168, 85, 247, 0.15);
    color: var(--violet);
  }

  .endpoint-path {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--cyan);
    font-weight: 500;
    white-space: nowrap;
  }

  .endpoint-desc {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .try-btn {
    flex-shrink: 0;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.05em;
    border-color: var(--cyan);
    color: var(--cyan);
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .try-btn:hover {
    background: rgba(131, 238, 213, 0.1);
    box-shadow: 0 0 12px rgba(131, 238, 213, 0.1);
  }

  .try-btn:disabled {
    opacity: 0.6;
    cursor: wait;
  }

  /* Spinner */
  .spinner {
    display: inline-block;
    width: 12px;
    height: 12px;
    border: 2px solid rgba(131, 238, 213, 0.3);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 0.6s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  /* Response */
  .response-area {
    border-top: 1px solid var(--border-subtle);
    background: rgba(0, 0, 0, 0.15);
  }

  .response-header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
    background: rgba(131, 238, 213, 0.02);
  }

  .response-label {
    font-family: var(--font-display);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-tertiary);
  }

  .status-code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 700;
  }

  .response-timing {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  .copy-btn {
    margin-left: auto;
    font-size: 10px;
    padding: 2px 8px;
  }

  .response-body {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    line-height: 1.6;
    color: var(--text-primary);
    padding: var(--space-4);
    margin: 0;
    overflow: auto;
    max-height: 400px;
    white-space: pre;
    background: var(--glass-bg);
    backdrop-filter: blur(var(--glass-blur));
  }
</style>
