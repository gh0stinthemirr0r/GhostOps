<script lang="ts">
  import StatusDot from '$components/StatusDot.svelte';
  import { apiStatus, config } from '$stores/settings';
  import { getApiStatus, getConfig, isTauri } from '$api/tauri';
  import { getRateLimitConfig, updateRateLimitConfig } from '$lib/api/tauri';
  import type { RateLimitConfig } from '$lib/types/ghost';

  // API Console - View 15

  // ── Types ──────────────────────────────────────────────────────────

  interface ApiEndpoint {
    method: 'GET' | 'POST' | 'DELETE' | 'WS';
    path: string;
    description: string;
    params?: { name: string; type: string; required: boolean; description: string }[];
  }

  interface EndpointGroup {
    name: string;
    expanded: boolean;
    endpoints: ApiEndpoint[];
  }

  interface WsMessage {
    id: number;
    timestamp: string;
    eventType: string;
    size: number;
    data: unknown;
  }

  // ── Endpoint registry ──────────────────────────────────────────────

  let endpointGroups: EndpointGroup[] = $state([
    {
      name: 'Telemetry',
      expanded: true,
      endpoints: [
        { method: 'GET', path: '/api/v1/snapshot', description: 'Full system snapshot with all metrics' },
        { method: 'GET', path: '/api/v1/snapshot/cpu', description: 'CPU information and current metrics' },
        { method: 'GET', path: '/api/v1/snapshot/gpu', description: 'GPU information and current metrics' },
        { method: 'GET', path: '/api/v1/snapshot/memory', description: 'Memory usage and swap statistics' },
        { method: 'GET', path: '/api/v1/snapshot/disks', description: 'Disk inventory and I/O metrics' },
        { method: 'GET', path: '/api/v1/snapshot/network', description: 'Network interfaces and throughput' },
        { method: 'GET', path: '/api/v1/snapshot/sensors', description: 'All sensor readings' },
        { method: 'GET', path: '/api/v1/snapshot/processes', description: 'Running process list' },
        { method: 'GET', path: '/api/v1/snapshot/battery', description: 'Battery state (if present)' },
      ],
    },
    {
      name: 'History',
      expanded: false,
      endpoints: [
        { method: 'GET', path: '/api/v1/history/cpu', description: 'Historical CPU metrics', params: [
          { name: 'since', type: 'string', required: false, description: 'ISO datetime start' },
          { name: 'until', type: 'string', required: false, description: 'ISO datetime end' },
          { name: 'limit', type: 'number', required: false, description: 'Max records to return' },
        ]},
        { method: 'GET', path: '/api/v1/history/sensors', description: 'Historical sensor data', params: [
          { name: 'sensor_id', type: 'string', required: false, description: 'Filter by sensor ID' },
          { name: 'limit', type: 'number', required: false, description: 'Max records' },
        ]},
        { method: 'GET', path: '/api/v1/history/snapshots', description: 'Historical full snapshots' },
      ],
    },
    {
      name: 'Alerts',
      expanded: false,
      endpoints: [
        { method: 'GET', path: '/api/v1/alerts', description: 'All triggered alerts' },
        { method: 'GET', path: '/api/v1/alerts/rules', description: 'Configured alert rules' },
        { method: 'POST', path: '/api/v1/alerts/rules', description: 'Create a new alert rule' },
        {
          method: 'DELETE',
          path: '/api/v1/alerts/rules/:id',
          description: 'Delete an alert rule',
          params: [{ name: 'id', type: 'string', required: true, description: 'Alert rule ID to delete' }],
        },
      ],
    },
    {
      name: 'Export',
      expanded: false,
      endpoints: [
        { method: 'POST', path: '/api/v1/export/csv', description: 'Generate CSV export' },
        { method: 'POST', path: '/api/v1/export/xlsx', description: 'Generate XLSX export' },
        { method: 'POST', path: '/api/v1/export/pdf', description: 'Generate PDF report' },
        { method: 'POST', path: '/api/v1/export/html', description: 'Generate HTML report' },
      ],
    },
    {
      name: 'Streaming',
      expanded: false,
      endpoints: [
        { method: 'WS', path: '/api/v1/ws/stream', description: 'Real-time event stream via WebSocket' },
      ],
    },
  ]);

  // ── Reactive state ─────────────────────────────────────────────────

  let selectedEndpoint: ApiEndpoint | null = $state(null);
  let responseStatus: number | null = $state(null);
  let responseBody = $state('');
  let responseTime = $state(0);
  let responsePath = $state('');
  let responseMethod = $state('');
  let isSending = $state(false);
  let paramValues: Record<string, string> = $state({});
  let copyFeedback = $state('');
  let copyJsonFeedback = $state('');
  let requestBody = $state('');
  let showBodyEditor = $state(false);

  // Pre-filled default bodies for POST endpoints
  const defaultPostBodies: Record<string, object> = {
    '/api/v1/alerts/rules': {
      name: 'New Rule',
      sensor_category: 'CpuTemperature',
      condition: 'GreaterThan',
      threshold: 90,
      severity: 'Warning',
      cooldown_secs: 60,
    },
    '/api/v1/export/csv': { title: 'GhostOps Report' },
    '/api/v1/export/xlsx': { title: 'GhostOps Report' },
    '/api/v1/export/pdf': { title: 'GhostOps Report' },
    '/api/v1/export/html': { title: 'GhostOps Report' },
  };

  // WebSocket state
  let ws: WebSocket | null = $state(null);
  let wsConnected = $state(false);
  let wsMessages: WsMessage[] = $state([]);
  let wsMessageCount = $state(0);
  let wsSessionStart: number | null = $state(null);
  let wsSessionDuration = $state('0s');
  let wsPaused = $state(false);
  let wsTimerInterval: ReturnType<typeof setInterval> | null = $state(null);
  let wsLogEl: HTMLDivElement | null = $state(null);
  let wsIdCounter = $state(0);

  // Phase 10: Rate Limiting
  let rateLimitConfig = $state<RateLimitConfig | null>(null);
  let rateLimitLoading = $state(false);
  let rateLimitSaving = $state(false);
  let rateLimitSaved = $state(false);
  let rateLimitError = $state<string | null>(null);
  const desktop = isTauri();

  // ── Derived values ─────────────────────────────────────────────────

  const port = $derived($apiStatus?.port ?? 7700);
  const address = $derived($apiStatus?.address ?? '0.0.0.0');
  const apiEnabled = $derived($apiStatus?.enabled ?? false);
  const authEnabled = $derived($apiStatus?.authenticated ?? false);
  const baseUrl = $derived(`http://localhost:${port}/api/v1`);
  const authToken = $derived($config?.api_auth_token ?? null);

  // ── Lifecycle ──────────────────────────────────────────────────────

  $effect(() => {
    if (!desktop) return disconnectWebSocket;
    getApiStatus().then((status) => {
      apiStatus.set(status);
    }).catch((err) => {
      console.error('[GhostOps] Failed to load API status:', err);
    });

    getConfig().then((cfg) => {
      config.set(cfg);
    }).catch((err) => {
      console.error('[GhostOps] Failed to load config:', err);
    });

    loadRateLimitConfig();

    return () => {
      disconnectWebSocket();
      if (wsTimerInterval) clearInterval(wsTimerInterval);
    };
  });

  // Auto-scroll WebSocket log
  $effect(() => {
    if (wsMessages.length && wsLogEl && !wsPaused) {
      wsLogEl.scrollTop = wsLogEl.scrollHeight;
    }
  });

  // ── Rate Limiting Functions ────────────────────────────────────────

  async function loadRateLimitConfig() {
    rateLimitLoading = true;
    try {
      rateLimitConfig = await getRateLimitConfig();
    } catch (err) {
      console.error('[GhostOps] Failed to load rate limit config:', err);
    } finally {
      rateLimitLoading = false;
    }
  }

  async function handleToggleRateLimit() {
    if (!rateLimitConfig) return;
    const updated = { ...rateLimitConfig, enabled: !rateLimitConfig.enabled };
    rateLimitSaving = true;
    try {
      await updateRateLimitConfig(updated);
      rateLimitConfig = updated;
    } catch (err) {
      console.error('[GhostOps] Failed to toggle rate limiting:', err);
    } finally {
      rateLimitSaving = false;
    }
  }

  async function handleSaveRateLimit() {
    if (!rateLimitConfig) return;
    rateLimitSaving = true;
    rateLimitError = null;
    rateLimitSaved = false;
    try {
      await updateRateLimitConfig(rateLimitConfig);
      rateLimitSaved = true;
      setTimeout(() => { rateLimitSaved = false; }, 3000);
    } catch (err) {
      rateLimitError = String(err);
      console.error('[GhostOps] Failed to save rate limit config:', err);
    } finally {
      rateLimitSaving = false;
    }
  }

  // ── Functions ──────────────────────────────────────────────────────

  function selectEndpoint(ep: ApiEndpoint) {
    selectedEndpoint = ep;
    responseStatus = null;
    responseBody = '';
    responseTime = 0;
    responsePath = '';
    responseMethod = '';
    paramValues = {};

    // Pre-fill POST body editor
    if (ep.method === 'POST') {
      const defaultBody = defaultPostBodies[ep.path];
      requestBody = defaultBody ? JSON.stringify(defaultBody, null, 2) : '{}';
      showBodyEditor = true;
    } else {
      requestBody = '';
      showBodyEditor = false;
    }
  }

  function toggleGroup(index: number) {
    endpointGroups[index] = { ...endpointGroups[index], expanded: !endpointGroups[index].expanded };
  }

  function buildRequestUrl(ep: ApiEndpoint): string {
    let resolvedPath = ep.path;
    const pathParamNames = new Set<string>();
    resolvedPath = resolvedPath.replace(/:([A-Za-z0-9_]+)/g, (_, paramName: string) => {
      pathParamNames.add(paramName);
      const val = paramValues[paramName]?.trim();
      return val ? encodeURIComponent(val) : `:${paramName}`;
    });

    let url = `http://localhost:${port}${resolvedPath}`;
    if (ep.params && ep.params.length > 0) {
      const queryParts: string[] = [];
      for (const p of ep.params) {
        if (pathParamNames.has(p.name)) continue;
        const val = paramValues[p.name];
        if (val && val.trim()) {
          queryParts.push(`${encodeURIComponent(p.name)}=${encodeURIComponent(val.trim())}`);
        }
      }
      if (queryParts.length > 0) {
        url += '?' + queryParts.join('&');
      }
    }
    return url;
  }

  function buildHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
    };
    if (authEnabled && authToken) {
      headers['Authorization'] = `Bearer ${authToken}`;
    }
    return headers;
  }

  async function sendRequest() {
    if (!selectedEndpoint || isSending) return;
    if (selectedEndpoint.method === 'WS') return;

    isSending = true;
    responseStatus = null;
    responseBody = '';
    responseTime = 0;
    responseMethod = selectedEndpoint.method;
    responsePath = selectedEndpoint.path;

    const url = buildRequestUrl(selectedEndpoint);
    const headers = buildHeaders();
    const start = performance.now();

    try {
      const fetchOptions: RequestInit = {
        method: selectedEndpoint.method,
        headers,
      };

      if (selectedEndpoint.method === 'POST') {
        fetchOptions.body = requestBody || '{}';
      }

      const response = await fetch(url, fetchOptions);
      responseTime = Math.round(performance.now() - start);
      responseStatus = response.status;

      const contentType = response.headers.get('content-type') || '';
      if (contentType.includes('application/json')) {
        const json = await response.json();
        responseBody = JSON.stringify(json, null, 2);
      } else {
        const text = await response.text();
        try {
          const parsed = JSON.parse(text);
          responseBody = JSON.stringify(parsed, null, 2);
        } catch {
          responseBody = text;
        }
      }
    } catch (err) {
      responseTime = Math.round(performance.now() - start);
      responseStatus = 0;
      responseBody = JSON.stringify({
        error: 'Request Failed',
        message: err instanceof Error ? err.message : String(err),
        hint: 'Ensure the GhostOps API server is running and accessible.',
      }, null, 2);
    } finally {
      isSending = false;
    }
  }

  async function tryEndpoint(ep: ApiEndpoint) {
    selectEndpoint(ep);
    if (ep.method === 'WS') return;
    // For POST endpoints, show body editor first and let user click Send
    if (ep.method === 'POST') return;
    // Wait a tick for state to settle, then fire
    await new Promise((r) => setTimeout(r, 0));
    sendRequest();
  }

  /**
   * Basic JSON syntax highlighter.
   * Wraps JSON tokens in <span> tags with CSS classes for coloring.
   * Safe to use with {@html} since input comes from JSON.stringify.
   */
  function highlightJson(json: string): string {
    // Escape HTML entities first to prevent injection
    const escaped = json
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;');

    // Apply syntax highlighting via regex replacements
    return escaped.replace(
      /("(?:\\.|[^"\\])*")\s*(:)|("(?:\\.|[^"\\])*")|((?:-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)(?=[,\s\n\r\]}]))|(\btrue\b|\bfalse\b)|(\bnull\b)/g,
      (match, key, colon, str, num, bool, nul) => {
        if (key) {
          return `<span class="json-key">${key}</span>${colon}`;
        }
        if (str) {
          return `<span class="json-string">${str}</span>`;
        }
        if (num) {
          return `<span class="json-number">${num}</span>`;
        }
        if (bool) {
          return `<span class="json-boolean">${bool}</span>`;
        }
        if (nul) {
          return `<span class="json-null">${nul}</span>`;
        }
        return match;
      }
    );
  }

  function copyBaseUrl() {
    navigator.clipboard.writeText(baseUrl).then(() => {
      copyFeedback = 'Copied!';
      setTimeout(() => { copyFeedback = ''; }, 1500);
    }).catch(() => {});
  }

  function copyResponseJson() {
    if (!responseBody) return;
    navigator.clipboard.writeText(responseBody).then(() => {
      copyJsonFeedback = 'Copied!';
      setTimeout(() => { copyJsonFeedback = ''; }, 1500);
    }).catch(() => {});
  }

  function statusCodeLabel(code: number): string {
    if (code === 0) return 'ERR';
    if (code === 200) return 'OK';
    if (code === 201) return 'Created';
    if (code === 204) return 'No Content';
    if (code === 400) return 'Bad Request';
    if (code === 401) return 'Unauthorized';
    if (code === 403) return 'Forbidden';
    if (code === 404) return 'Not Found';
    if (code === 500) return 'Server Error';
    return String(code);
  }

  function statusCodeColor(code: number): string {
    if (code === 0) return 'tag-red';
    if (code >= 200 && code < 300) return 'tag-green';
    if (code >= 400 && code < 500) return 'tag-amber';
    if (code >= 500) return 'tag-red';
    return 'tag-cyan';
  }

  function methodBadgeClass(method: string): string {
    return 'method-badge method-' + method.toLowerCase();
  }

  // ── WebSocket ──────────────────────────────────────────────────────

  function connectWebSocket() {
    if (wsConnected || ws) return;

    const wsUrl = `ws://localhost:${port}/api/v1/ws/stream`;
    try {
      const socket = new WebSocket(wsUrl);

      socket.onopen = () => {
        wsConnected = true;
        wsSessionStart = Date.now();
        wsMessageCount = 0;
        wsMessages = [];
        wsIdCounter = 0;
        startSessionTimer();
      };

      socket.onmessage = (event) => {
        wsMessageCount++;
        wsIdCounter++;

        let eventType = 'unknown';
        let parsed: unknown = null;
        try {
          parsed = JSON.parse(event.data);
          if (parsed && typeof parsed === 'object' && 'type' in (parsed as Record<string, unknown>)) {
            eventType = String((parsed as Record<string, unknown>).type);
          } else if (parsed && typeof parsed === 'object' && 'event' in (parsed as Record<string, unknown>)) {
            eventType = String((parsed as Record<string, unknown>).event);
          }
        } catch {
          eventType = 'text';
          parsed = event.data;
        }

        const msg: WsMessage = {
          id: wsIdCounter,
          timestamp: new Date().toISOString(),
          eventType,
          size: typeof event.data === 'string' ? event.data.length : 0,
          data: parsed,
        };

        wsMessages = [...wsMessages.slice(-99), msg];
      };

      socket.onclose = () => {
        wsConnected = false;
        ws = null;
        stopSessionTimer();
      };

      socket.onerror = () => {
        wsConnected = false;
        ws = null;
        stopSessionTimer();
      };

      ws = socket;
    } catch (err) {
      console.error('[GhostOps] WebSocket connection error:', err);
    }
  }

  function disconnectWebSocket() {
    if (ws) {
      ws.close();
      ws = null;
    }
    wsConnected = false;
    stopSessionTimer();
  }

  function clearWsMessages() {
    wsMessages = [];
    wsMessageCount = 0;
    wsIdCounter = 0;
  }

  function toggleWsPause() {
    wsPaused = !wsPaused;
  }

  function startSessionTimer() {
    if (wsTimerInterval) clearInterval(wsTimerInterval);
    wsTimerInterval = setInterval(() => {
      if (wsSessionStart) {
        const elapsed = Math.floor((Date.now() - wsSessionStart) / 1000);
        const mins = Math.floor(elapsed / 60);
        const secs = elapsed % 60;
        wsSessionDuration = mins > 0 ? `${mins}m ${secs}s` : `${secs}s`;
      }
    }, 1000);
  }

  function stopSessionTimer() {
    if (wsTimerInterval) {
      clearInterval(wsTimerInterval);
      wsTimerInterval = null;
    }
  }

  function formatWsTimestamp(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleTimeString('en-US', { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' }) +
      '.' + String(d.getMilliseconds()).padStart(3, '0');
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return bytes + ' B';
    return (bytes / 1024).toFixed(1) + ' KB';
  }
</script>

<div class="page-api">
  {#if desktop}
  <!-- API Status Panel -->
  <div class="glass-panel animate-in" style="animation-delay: 0ms;">
    <div class="api-status-bar">
      <div class="api-status-item">
        <StatusDot status={apiEnabled ? 'ok' : 'critical'} size={10} />
        <span class="api-status-label" style="color: {apiEnabled ? 'var(--green)' : 'var(--red)'}; font-weight: 700; text-transform: uppercase;">
          {apiEnabled ? 'ONLINE' : 'OFFLINE'}
        </span>
      </div>

      <div class="api-status-divider"></div>

      <div class="api-status-item">
        <span class="api-status-key">Port</span>
        <span class="api-status-value">{port}</span>
      </div>

      <div class="api-status-divider"></div>

      <div class="api-status-item">
        <span class="api-status-key">Address</span>
        <span class="api-status-value">{address}</span>
      </div>

      <div class="api-status-divider"></div>

      <div class="api-status-item">
        <span class="api-status-key">Auth</span>
        <span class="api-status-value" style="color: {authEnabled ? 'var(--green)' : 'var(--text-tertiary)'};">
          {authEnabled ? 'Bearer Token ENABLED' : 'No Auth'}
        </span>
      </div>

      <div class="api-status-divider"></div>

      <div class="api-status-item api-base-url">
        <span class="api-status-key">Base URL</span>
        <code class="api-status-value" style="color: var(--cyan);">{baseUrl}</code>
        <button class="btn-copy" onclick={copyBaseUrl} title="Copy Base URL">
          {copyFeedback || 'COPY'}
        </button>
      </div>
    </div>
  </div>

  <!-- Rate Limiting Section -->
  <div class="glass-panel animate-in" style="animation-delay: 40ms;">
    <div class="panel-header">
      <span class="panel-title">Rate Limiting</span>
    </div>
    <div class="panel-body">
      {#if rateLimitLoading}
        <div class="rl-loading">Loading rate limit configuration...</div>
      {:else if rateLimitConfig}
        <div class="rl-grid">
          <!-- Enable/Disable Toggle -->
          <div class="rl-row">
            <div class="rl-row-info">
              <span class="rl-row-label">Rate Limiting</span>
              <span class="rl-row-desc">Enable or disable request rate limiting for the API</span>
            </div>
            <button
              class="rl-toggle"
              class:active={rateLimitConfig.enabled}
              onclick={handleToggleRateLimit}
              disabled={rateLimitSaving}
              aria-label={rateLimitConfig.enabled ? 'Disable rate limiting' : 'Enable rate limiting'}
            ></button>
          </div>

          <!-- Current Limits -->
          <div class="rl-row">
            <div class="rl-row-info">
              <span class="rl-row-label">Requests per Minute</span>
              <span class="rl-row-desc">Maximum number of API requests allowed per minute</span>
            </div>
            <div class="rl-row-control">
              <input
                type="number"
                class="rl-input"
                min="1"
                max="10000"
                value={rateLimitConfig.requests_per_minute}
                oninput={(e) => {
                  if (rateLimitConfig) {
                    rateLimitConfig = { ...rateLimitConfig, requests_per_minute: parseInt((e.target as HTMLInputElement).value) || 60 };
                  }
                }}
                disabled={!rateLimitConfig.enabled}
              />
              <span class="rl-unit">req/min</span>
            </div>
          </div>

          <div class="rl-row">
            <div class="rl-row-info">
              <span class="rl-row-label">Burst Size</span>
              <span class="rl-row-desc">Maximum burst of requests allowed before throttling</span>
            </div>
            <div class="rl-row-control">
              <input
                type="number"
                class="rl-input"
                min="1"
                max="1000"
                value={rateLimitConfig.burst_size}
                oninput={(e) => {
                  if (rateLimitConfig) {
                    rateLimitConfig = { ...rateLimitConfig, burst_size: parseInt((e.target as HTMLInputElement).value) || 10 };
                  }
                }}
                disabled={!rateLimitConfig.enabled}
              />
              <span class="rl-unit">requests</span>
            </div>
          </div>

          <div class="rl-row">
            <div class="rl-row-info">
              <span class="rl-row-label">WebSocket Messages/sec</span>
              <span class="rl-row-desc">Maximum WebSocket messages per second per connection</span>
            </div>
            <div class="rl-row-control">
              <input
                type="number"
                class="rl-input"
                min="1"
                max="1000"
                value={rateLimitConfig.websocket_messages_per_second}
                oninput={(e) => {
                  if (rateLimitConfig) {
                    rateLimitConfig = { ...rateLimitConfig, websocket_messages_per_second: parseInt((e.target as HTMLInputElement).value) || 10 };
                  }
                }}
                disabled={!rateLimitConfig.enabled}
              />
              <span class="rl-unit">msg/sec</span>
            </div>
          </div>

          <div class="rl-row">
            <div class="rl-row-info">
              <span class="rl-row-label">Export Requests/hour</span>
              <span class="rl-row-desc">Maximum export operations allowed per hour</span>
            </div>
            <div class="rl-row-control">
              <input
                type="number"
                class="rl-input"
                min="1"
                max="100"
                value={rateLimitConfig.export_requests_per_hour}
                oninput={(e) => {
                  if (rateLimitConfig) {
                    rateLimitConfig = { ...rateLimitConfig, export_requests_per_hour: parseInt((e.target as HTMLInputElement).value) || 10 };
                  }
                }}
                disabled={!rateLimitConfig.enabled}
              />
              <span class="rl-unit">req/hr</span>
            </div>
          </div>

          <!-- Whitelist IPs -->
          <div class="rl-row rl-row-col">
            <div class="rl-row-info">
              <span class="rl-row-label">Whitelisted IPs</span>
              <span class="rl-row-desc">IP addresses exempt from rate limiting</span>
            </div>
            <div class="rl-whitelist">
              {#if rateLimitConfig.whitelist_ips.length > 0}
                <div class="rl-whitelist-tags">
                  {#each rateLimitConfig.whitelist_ips as ip}
                    <span class="rl-whitelist-tag">
                      <code>{ip}</code>
                    </span>
                  {/each}
                </div>
              {:else}
                <span class="rl-whitelist-empty">No whitelisted IPs. All clients are rate limited.</span>
              {/if}
            </div>
          </div>

        </div>

        <!-- Save Button -->
        <div class="rl-actions">
          <button
            class="btn btn-primary rl-save-btn"
            onclick={handleSaveRateLimit}
            disabled={rateLimitSaving}
          >
            {rateLimitSaving ? 'Saving...' : 'Save Rate Limit Config'}
          </button>
          {#if rateLimitSaved}
            <span class="rl-save-ok">Saved</span>
          {/if}
          {#if rateLimitError}
            <span class="rl-save-err">{rateLimitError}</span>
          {/if}
        </div>
      {:else}
        <div class="rl-loading">Failed to load rate limit configuration.</div>
      {/if}
    </div>
  </div>

  {:else}
    <div class="glass-panel panel-body">
      <div class="panel-title">API reference</div>
      <p>Server status and configuration are available in the desktop app.</p>
    </div>
  {/if}

  <!-- Two-column Layout -->
  <div class="api-console-layout animate-in" style="animation-delay: 80ms;">
    <!-- Endpoint Explorer (Left) -->
    <div class="glass-panel endpoint-sidebar">
      <div class="panel-header">
        <span class="panel-title">Endpoints</span>
        <span class="count-badge">{endpointGroups.reduce((sum, g) => sum + g.endpoints.length, 0)}</span>
      </div>
      <div class="panel-body" style="padding: var(--space-2);">
        <div class="api-endpoint-list">
          {#each endpointGroups as group, gi}
            <div class="endpoint-group">
              <button class="endpoint-group-header" onclick={() => toggleGroup(gi)}>
                <span class="group-toggle">{group.expanded ? '\u25BE' : '\u25B8'}</span>
                <span class="group-name">{group.name}</span>
                <span class="group-count">{group.endpoints.length}</span>
              </button>
              {#if group.expanded}
                {#each group.endpoints as ep}
                  <div class="api-endpoint-row">
                    <button
                      class="api-endpoint"
                      class:active={selectedEndpoint === ep}
                      onclick={() => selectEndpoint(ep)}
                    >
                      <span class={methodBadgeClass(ep.method)}>{ep.method}</span>
                      <span class="endpoint-path">{ep.path}</span>
                    </button>
                    <button
                      class="btn-try"
                      onclick={() => tryEndpoint(ep)}
                      title="Send request"
                    >
                      TRY
                    </button>
                  </div>
                {/each}
              {/if}
            </div>
          {/each}
        </div>
      </div>
    </div>

    <!-- Request/Response Panel (Right) -->
    <div class="request-panel">
      {#if selectedEndpoint}
        <!-- Request Builder -->
        <div class="glass-panel">
          <div class="panel-header">
            <span class="panel-title">Request</span>
            {#if selectedEndpoint.method === 'WS'}
              <span class="tag tag-violet" style="font-size: 10px;">WebSocket</span>
            {/if}
          </div>
          <div class="panel-body">
            <!-- URL Display -->
            <div class="request-url">
              <span class={methodBadgeClass(selectedEndpoint.method)}>{selectedEndpoint.method}</span>
              <span class="url-text">http://localhost:{port}{selectedEndpoint.path}</span>
            </div>

            <p style="font-size: var(--text-sm); color: var(--text-secondary); margin: var(--space-3) 0;">
              {selectedEndpoint.description}
            </p>

            {#if authEnabled && authToken}
              <div class="auth-info">
                <span class="auth-label">Authorization</span>
                <code class="auth-value">Bearer {authToken.slice(0, 8)}{'*'.repeat(Math.max(0, (authToken?.length ?? 0) - 8))}</code>
              </div>
            {/if}

            <!-- Parameters -->
            {#if selectedEndpoint.params && selectedEndpoint.params.length > 0}
              <div class="params-section">
                <h4 class="params-heading">Parameters</h4>
                {#each selectedEndpoint.params as param}
                  <div class="param-row">
                    <div class="param-info">
                      <span class="param-name">{param.name}</span>
                      <span class="param-type">{param.type}</span>
                      {#if param.required}
                        <span class="tag tag-red" style="font-size: 8px;">required</span>
                      {/if}
                    </div>
                    <input
                      type="text"
                      class="form-input"
                      placeholder={param.description}
                      style="font-size: 12px; padding: 4px 8px;"
                      value={paramValues[param.name] ?? ''}
                      oninput={(e) => { paramValues[param.name] = (e.target as HTMLInputElement).value; }}
                    />
                  </div>
                {/each}
              </div>
            {/if}

            <!-- POST Body Editor -->
            {#if showBodyEditor && selectedEndpoint.method === 'POST'}
              <div class="body-editor-section">
                <h4 class="params-heading">Request Body</h4>
                <textarea
                  class="body-editor"
                  bind:value={requestBody}
                  spellcheck="false"
                  rows="8"
                  placeholder={'{}'}
                ></textarea>
              </div>
            {/if}

            <!-- Action buttons -->
            <div class="request-actions">
              {#if selectedEndpoint.method === 'WS'}
                {#if !wsConnected}
                  <button class="btn btn-primary" onclick={connectWebSocket}>
                    CONNECT
                  </button>
                {:else}
                  <button class="btn btn-danger" onclick={disconnectWebSocket}>
                    DISCONNECT
                  </button>
                {/if}
              {:else}
                <button class="btn btn-primary" onclick={sendRequest} disabled={isSending}>
                  {isSending ? 'Sending...' : 'Send Request'}
                </button>
              {/if}
            </div>
          </div>
        </div>

        <!-- Response Viewer -->
        {#if responseStatus !== null}
          <div class="glass-panel animate-in" style="animation-delay: 0ms;">
            <div class="panel-header">
              <span class="panel-title">Response</span>
              <div class="panel-actions">
                <span class={methodBadgeClass(responseMethod)} style="font-size: 9px;">{responseMethod}</span>
                <code class="response-path">{responsePath}</code>
                <span class="tag {statusCodeColor(responseStatus)}" style="font-size: 11px; padding: 3px 10px;">
                  {responseStatus === 0 ? 'ERR' : responseStatus} {statusCodeLabel(responseStatus)}
                </span>
                <span class="response-time">{responseTime}ms</span>
                <button class="btn-copy" onclick={copyResponseJson} title="Copy JSON">
                  {copyJsonFeedback || 'COPY'}
                </button>
              </div>
            </div>
            <div class="panel-body" style="padding: 0;">
              <pre class="json-viewer"><code>{@html highlightJson(responseBody)}</code></pre>
            </div>
          </div>
        {/if}

        <!-- WebSocket Monitor -->
        {#if selectedEndpoint.method === 'WS' && wsConnected}
          <div class="glass-panel animate-in" style="animation-delay: 60ms;">
            <div class="panel-header">
              <span class="panel-title">WebSocket Monitor</span>
              <div class="panel-actions">
                <StatusDot status={wsConnected ? 'ok' : 'critical'} size={8} />
                <span class="ws-stat">
                  <span class="ws-stat-key">Messages</span>
                  <span class="ws-stat-value">{wsMessageCount}</span>
                </span>
                <span class="ws-stat">
                  <span class="ws-stat-key">Duration</span>
                  <span class="ws-stat-value">{wsSessionDuration}</span>
                </span>
              </div>
            </div>
            <div class="ws-controls">
              <button class="btn {wsPaused ? 'btn-primary' : ''}" onclick={toggleWsPause}>
                {wsPaused ? 'RESUME' : 'PAUSE'}
              </button>
              <button class="btn" onclick={clearWsMessages}>CLEAR</button>
              <button class="btn btn-danger" onclick={disconnectWebSocket}>DISCONNECT</button>
            </div>
            <div class="ws-log" bind:this={wsLogEl}>
              {#if wsMessages.length === 0}
                <div class="ws-empty">Waiting for messages...</div>
              {:else}
                {#each wsMessages as msg (msg.id)}
                  <div class="ws-message">
                    <span class="ws-msg-time">{formatWsTimestamp(msg.timestamp)}</span>
                    <span class="ws-msg-type">{msg.eventType}</span>
                    <span class="ws-msg-size">{formatBytes(msg.size)}</span>
                  </div>
                {/each}
              {/if}
            </div>
          </div>
        {/if}
      {:else}
        <div class="glass-panel empty-state">
          <div class="empty-state-content">
            <div class="empty-state-icon">&lt;/&gt;</div>
            <p class="empty-state-title">API Console</p>
            <p class="empty-state-hint">Select an endpoint from the sidebar to begin testing</p>
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  /* ── Page Layout ──────────────────────────────────────────────────── */

  .page-api {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    height: 100%;
    position: relative;
    z-index: 1;
  }

  /* ── API Status Bar ───────────────────────────────────────────────── */

  .api-status-bar {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-3) var(--space-4);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    flex-wrap: wrap;
  }

  .api-status-item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .api-status-key {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .api-status-value {
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .api-status-label {
    font-family: var(--font-display);
    font-size: var(--text-sm);
    letter-spacing: 0.08em;
  }

  .api-status-divider {
    width: 1px;
    height: 16px;
    background: var(--border-subtle);
  }

  .api-base-url {
    margin-left: auto;
  }

  .btn-copy {
    padding: 2px 8px;
    background: rgba(131, 238, 213, 0.08);
    border: 1px solid rgba(131, 238, 213, 0.2);
    border-radius: var(--radius-md);
    color: var(--cyan);
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    white-space: nowrap;
  }

  .btn-copy:hover {
    background: rgba(131, 238, 213, 0.15);
    border-color: rgba(131, 238, 213, 0.4);
  }

  /* ── Rate Limiting Section ─────────────────────────────────────────── */

  .rl-loading {
    font-size: var(--text-sm);
    color: var(--text-tertiary);
    font-style: italic;
    padding: var(--space-3) 0;
  }

  .rl-grid {
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .rl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-3) 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .rl-row:last-child {
    border-bottom: none;
  }

  .rl-row-col {
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .rl-row-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .rl-row-label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .rl-row-desc {
    font-size: 12px;
    color: var(--text-tertiary);
    line-height: 1.4;
  }

  .rl-row-control {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .rl-input {
    width: 80px;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-default);
    background: var(--glass-bg);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 13px;
    outline: none;
    text-align: right;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .rl-input:focus {
    border-color: var(--cyan);
    box-shadow: 0 0 0 3px rgba(131, 238, 213, 0.1);
  }

  .rl-input:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .rl-unit {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  .rl-toggle {
    width: 40px;
    height: 22px;
    border-radius: 11px;
    border: 1px solid var(--border-default);
    background: rgba(255, 255, 255, 0.06);
    cursor: pointer;
    position: relative;
    transition: all 200ms var(--ease-smooth);
    padding: 0;
    flex-shrink: 0;
  }

  .rl-toggle::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-tertiary);
    transition: all 200ms var(--ease-smooth);
  }

  .rl-toggle.active {
    background: rgba(131, 238, 213, 0.2);
    border-color: var(--cyan);
  }

  .rl-toggle.active::after {
    left: 20px;
    background: var(--cyan);
  }

  .rl-whitelist {
    width: 100%;
  }

  .rl-whitelist-tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .rl-whitelist-tag {
    padding: 2px 8px;
    background: rgba(131, 238, 213, 0.06);
    border: 1px solid rgba(131, 238, 213, 0.15);
    border-radius: var(--radius-md);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--cyan);
  }

  .rl-whitelist-tag code {
    font-family: inherit;
  }

  .rl-whitelist-empty {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    font-style: italic;
  }

  .rl-actions {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding-top: var(--space-4);
    margin-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  .rl-save-btn {
    font-size: var(--text-xs);
    padding: var(--space-2) var(--space-4);
  }

  .rl-save-ok {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--green);
    font-weight: 600;
  }

  .rl-save-err {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--red);
  }

  /* ── Console Layout ───────────────────────────────────────────────── */

  .api-console-layout {
    display: grid;
    grid-template-columns: 380px 1fr;
    gap: var(--space-4);
    flex: 1;
    min-height: 0;
  }

  /* ── Endpoint Sidebar ─────────────────────────────────────────────── */

  .endpoint-sidebar {
    overflow-y: auto;
    max-height: calc(100vh - 200px);
  }

  .api-endpoint-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .endpoint-group {
    margin-bottom: 2px;
  }

  .endpoint-group-header {
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-family: var(--font-body);
    font-size: var(--text-sm);
    font-weight: 600;
    cursor: pointer;
    transition: background var(--duration-fast) var(--ease-smooth);
    border-radius: var(--radius-sm);
    text-align: left;
  }

  .endpoint-group-header:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .group-toggle {
    font-size: 10px;
    color: var(--text-tertiary);
    width: 12px;
  }

  .group-name {
    flex: 1;
  }

  .group-count {
    font-family: var(--font-mono);
    font-size: 9px;
    color: var(--text-tertiary);
    padding: 1px 5px;
    background: rgba(255, 255, 255, 0.04);
    border-radius: var(--radius-full);
  }

  .api-endpoint-row {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .api-endpoint {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-5);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    border-radius: var(--radius-sm);
    text-align: left;
    min-width: 0;
    overflow: hidden;
  }

  .api-endpoint:hover {
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-primary);
  }

  .api-endpoint.active {
    background: rgba(131, 238, 213, 0.06);
    color: var(--text-primary);
    border-left: 2px solid var(--cyan);
    padding-left: calc(var(--space-5) - 2px);
  }

  .endpoint-path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .btn-try {
    padding: 2px 6px;
    background: rgba(131, 238, 213, 0.06);
    border: 1px solid rgba(131, 238, 213, 0.15);
    border-radius: var(--radius-sm);
    color: var(--cyan);
    font-family: var(--font-mono);
    font-size: 8px;
    font-weight: 700;
    letter-spacing: 0.1em;
    cursor: pointer;
    transition: all var(--duration-fast) var(--ease-smooth);
    flex-shrink: 0;
    opacity: 0;
    margin-right: var(--space-2);
  }

  .api-endpoint-row:hover .btn-try {
    opacity: 1;
  }

  .btn-try:hover {
    background: rgba(131, 238, 213, 0.15);
    border-color: var(--cyan);
  }

  /* ── Method Badges ────────────────────────────────────────────────── */

  .method-badge {
    font-family: var(--font-mono);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.06em;
    padding: 2px 6px;
    border-radius: 4px;
    text-transform: uppercase;
    flex-shrink: 0;
    text-align: center;
    min-width: 36px;
    line-height: 1.4;
  }

  .method-get {
    background: rgba(16, 185, 129, 0.12);
    color: var(--green);
    border: 1px solid rgba(16, 185, 129, 0.25);
  }

  .method-post {
    background: rgba(131, 238, 213, 0.1);
    color: var(--cyan);
    border: 1px solid rgba(131, 238, 213, 0.25);
  }

  .method-delete {
    background: rgba(239, 68, 68, 0.12);
    color: var(--red);
    border: 1px solid rgba(239, 68, 68, 0.25);
  }

  .method-ws {
    background: rgba(168, 85, 247, 0.12);
    color: var(--violet);
    border: 1px solid rgba(168, 85, 247, 0.25);
  }

  /* ── Request Panel ────────────────────────────────────────────────── */

  .request-panel {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
    overflow-y: auto;
    max-height: calc(100vh - 200px);
  }

  .request-url {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }

  .url-text {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--text-primary);
    word-break: break-all;
  }

  .auth-info {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: rgba(16, 185, 129, 0.04);
    border: 1px solid rgba(16, 185, 129, 0.12);
    border-radius: var(--radius-md);
    margin-top: var(--space-2);
  }

  .auth-label {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    flex-shrink: 0;
  }

  .auth-value {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--green);
    word-break: break-all;
  }

  .params-section {
    margin-top: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .params-heading {
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin-bottom: var(--space-2);
    font-weight: 600;
  }

  .param-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }

  .param-info {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 160px;
  }

  .param-name {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    color: var(--cyan);
    font-weight: 600;
  }

  .param-type {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
  }

  .request-actions {
    margin-top: var(--space-3);
    display: flex;
    gap: var(--space-2);
  }

  /* ── POST Body Editor ─────────────────────────────────────────────── */

  .body-editor-section {
    margin-top: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .body-editor {
    width: 100%;
    min-height: 120px;
    padding: var(--space-3);
    background: rgba(0, 0, 0, 0.25);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    line-height: 1.6;
    resize: vertical;
    tab-size: 2;
    white-space: pre;
    outline: none;
    transition: border-color var(--duration-fast) var(--ease-smooth);
  }

  .body-editor:focus {
    border-color: rgba(131, 238, 213, 0.4);
  }

  .body-editor::placeholder {
    color: var(--text-tertiary);
  }

  /* ── Response Panel ───────────────────────────────────────────────── */

  .response-path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .response-time {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
  }

  .json-viewer {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    line-height: 1.6;
    color: var(--text-primary);
    background: rgba(0, 0, 0, 0.25);
    padding: var(--space-4);
    max-height: 400px;
    overflow: auto;
    white-space: pre;
    tab-size: 2;
    border-radius: 0 0 var(--radius-md) var(--radius-md);
    margin: 0;
  }

  .json-viewer code {
    font-family: inherit;
    font-size: inherit;
    color: inherit;
  }

  /* ── WebSocket Monitor ────────────────────────────────────────────── */

  .ws-controls {
    display: flex;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4);
    border-top: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
  }

  .ws-controls .btn {
    font-size: var(--text-xs);
    padding: var(--space-1) var(--space-3);
  }

  .ws-stat {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .ws-stat-key {
    color: var(--text-tertiary);
  }

  .ws-stat-value {
    color: var(--cyan);
    font-weight: 600;
  }

  .ws-log {
    max-height: 320px;
    overflow-y: auto;
    padding: var(--space-2);
  }

  .ws-message {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-2);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    border-bottom: 1px solid rgba(255, 255, 255, 0.02);
    transition: background var(--duration-fast) var(--ease-smooth);
  }

  .ws-message:hover {
    background: rgba(255, 255, 255, 0.02);
  }

  .ws-msg-time {
    color: var(--text-tertiary);
    flex-shrink: 0;
    min-width: 90px;
  }

  .ws-msg-type {
    color: var(--violet);
    font-weight: 600;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ws-msg-size {
    color: var(--text-tertiary);
    flex-shrink: 0;
    min-width: 60px;
    text-align: right;
  }

  .ws-empty {
    padding: var(--space-6);
    text-align: center;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  /* ── Empty State ──────────────────────────────────────────────────── */

  .empty-state {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 500px;
  }

  .empty-state-content {
    text-align: center;
  }

  .empty-state-icon {
    font-family: var(--font-mono);
    font-size: var(--text-3xl);
    color: var(--cyan);
    opacity: 0.15;
    margin-bottom: var(--space-4);
    font-weight: 700;
  }

  .empty-state-title {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    color: var(--text-secondary);
    letter-spacing: 0.08em;
    margin-bottom: var(--space-2);
  }

  .empty-state-hint {
    color: var(--text-tertiary);
    font-size: var(--text-sm);
  }

  /* ── Tag overrides for violet ─────────────────────────────────────── */

  .tag-violet {
    background: rgba(168, 85, 247, 0.12);
    color: var(--violet);
    border: 1px solid rgba(168, 85, 247, 0.25);
  }

  /* ── Panel actions layout fix ─────────────────────────────────────── */

  .panel-actions {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  /* ── Scrollbar Styling ────────────────────────────────────────────── */

  .endpoint-sidebar::-webkit-scrollbar,
  .request-panel::-webkit-scrollbar,
  .json-viewer::-webkit-scrollbar,
  .ws-log::-webkit-scrollbar {
    width: 4px;
  }

  .endpoint-sidebar::-webkit-scrollbar-track,
  .request-panel::-webkit-scrollbar-track,
  .json-viewer::-webkit-scrollbar-track,
  .ws-log::-webkit-scrollbar-track {
    background: transparent;
  }

  .endpoint-sidebar::-webkit-scrollbar-thumb,
  .request-panel::-webkit-scrollbar-thumb,
  .json-viewer::-webkit-scrollbar-thumb,
  .ws-log::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.08);
    border-radius: 2px;
  }

  .endpoint-sidebar::-webkit-scrollbar-thumb:hover,
  .request-panel::-webkit-scrollbar-thumb:hover,
  .json-viewer::-webkit-scrollbar-thumb:hover,
  .ws-log::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.15);
  }

  /* ── JSON Syntax Highlighting ──────────────────────────────────── */

  .json-viewer :global(.json-key) {
    color: var(--cyan);
  }

  .json-viewer :global(.json-string) {
    color: var(--green);
  }

  .json-viewer :global(.json-number) {
    color: var(--violet);
  }

  .json-viewer :global(.json-boolean) {
    color: var(--amber);
  }

  .json-viewer :global(.json-null) {
    color: var(--text-tertiary);
  }
</style>

