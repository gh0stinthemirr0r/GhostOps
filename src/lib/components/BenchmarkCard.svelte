<script lang="ts">
  import GaugeRing from './GaugeRing.svelte';
  import type { BenchmarkResult } from '$types/ghost';
  import type { Snippet } from 'svelte';

  interface Props {
    testType: string;
    title: string;
    description: string;
    icon: string;
    latest: BenchmarkResult | null;
    best: BenchmarkResult | null;
    running: boolean;
    progress: number;
    onRun: () => void;
    anyRunning: boolean;
    children?: Snippet;
  }

  let {
    testType,
    title,
    description,
    icon,
    latest,
    best,
    running,
    progress,
    onRun,
    anyRunning,
    children
  }: Props = $props();

  let elapsedSeconds = $state(0);
  let timerInterval: ReturnType<typeof setInterval> | null = null;

  const scoreDisplay = $derived(
    latest ? latest.score.toLocaleString() : '\u2014'
  );

  const unitDisplay = $derived(
    latest ? latest.unit : ''
  );

  const bestScoreDisplay = $derived(
    best ? best.score.toLocaleString() : null
  );

  const bestUnitDisplay = $derived(
    best ? best.unit : ''
  );

  const elapsedDisplay = $derived.by(() => {
    const mins = Math.floor(elapsedSeconds / 60);
    const secs = elapsedSeconds % 60;
    return mins > 0
      ? `${mins}:${secs.toString().padStart(2, '0')}`
      : `${secs}s`;
  });

  $effect(() => {
    if (running) {
      elapsedSeconds = 0;
      timerInterval = setInterval(() => {
        elapsedSeconds += 1;
      }, 1000);
    } else {
      if (timerInterval) {
        clearInterval(timerInterval);
        timerInterval = null;
      }
    }

    return () => {
      if (timerInterval) {
        clearInterval(timerInterval);
        timerInterval = null;
      }
    };
  });
</script>

<div class="benchmark-card glass-panel" class:running>
  <div class="card-header">
    <span class="card-icon">{icon}</span>
    <span class="card-title">{title}</span>
    {#if running}
      <span class="running-badge">RUNNING...</span>
    {/if}
  </div>

  {#if running}
    <!-- Running state -->
    <div class="running-body">
      <div class="gauge-container">
        <GaugeRing
          value={progress}
          max={100}
          size={100}
          strokeWidth={6}
          label="%"
          unit=""
          color="var(--cyan)"
        />
      </div>
      <div class="elapsed">
        <span class="elapsed-label">Elapsed</span>
        <span class="elapsed-time">{elapsedDisplay}</span>
      </div>
    </div>
  {:else}
    <!-- Idle state -->
    <div class="idle-body">
      <p class="card-description">{description}</p>

      <div class="score-section">
        <span class="score-value">{scoreDisplay}</span>
        {#if unitDisplay}
          <span class="score-unit">{unitDisplay}</span>
        {/if}
      </div>

      {#if bestScoreDisplay}
        <div class="best-score">
          <span>{'\u{1F451}'} Best:</span>
          <span class="best-value">{bestScoreDisplay} {bestUnitDisplay}</span>
          {#if best?.timestamp}
            <span class="best-date">{new Date(best.timestamp).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })}</span>
          {/if}
        </div>
      {/if}

      {#if children}
        {@render children()}
      {/if}
    </div>

    <div class="card-footer">
      <button
        class="btn btn-primary run-btn"
        onclick={onRun}
        disabled={anyRunning}
        aria-label="Run {title} benchmark"
      >
        {'\u25B6'} RUN TEST
      </button>
    </div>
  {/if}
</div>

<style>
  .benchmark-card {
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    transition: all var(--duration-normal) var(--ease-smooth);
  }

  .benchmark-card.running {
    border-color: var(--cyan);
    box-shadow:
      0 0 20px rgba(131, 238, 213, 0.15),
      0 0 40px rgba(131, 238, 213, 0.05);
    animation: borderPulse 2s ease-in-out infinite;
  }

  @keyframes borderPulse {
    0%, 100% {
      border-color: rgba(131, 238, 213, 0.5);
      box-shadow: 0 0 20px rgba(131, 238, 213, 0.15), 0 0 40px rgba(131, 238, 213, 0.05);
    }
    50% {
      border-color: rgba(131, 238, 213, 0.8);
      box-shadow: 0 0 30px rgba(131, 238, 213, 0.25), 0 0 60px rgba(131, 238, 213, 0.1);
    }
  }

  .card-header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .card-icon {
    font-size: 18px;
  }

  .card-title {
    font-family: var(--font-display);
    font-size: var(--text-md);
    font-weight: 700;
    color: var(--text-primary);
  }

  .running-badge {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
    color: var(--cyan);
    padding: 2px 8px;
    background: rgba(131, 238, 213, 0.1);
    border-radius: var(--radius-full);
    animation: pulse 1.5s ease-in-out infinite;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.5; }
  }

  .card-description {
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-bottom: var(--space-4);
    line-height: 1.5;
  }

  .score-section {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
  }

  .score-value {
    font-family: var(--font-display);
    font-size: 2rem;
    font-weight: 900;
    background: var(--gradient-neon);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    background-clip: text;
    line-height: 1.1;
  }

  .score-unit {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    text-transform: uppercase;
  }

  .best-score {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
    color: var(--text-secondary);
    margin-bottom: var(--space-4);
  }

  .best-value {
    font-family: var(--font-mono);
    font-weight: 600;
    color: var(--amber);
  }

  .best-date {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--text-tertiary);
    margin-left: var(--space-1);
  }

  .idle-body {
    flex: 1;
  }

  .running-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-4);
    padding: var(--space-4) 0;
  }

  .gauge-container {
    display: flex;
    justify-content: center;
  }

  .elapsed {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }

  .elapsed-label {
    font-size: 10px;
    color: var(--text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.1em;
  }

  .elapsed-time {
    font-family: var(--font-mono);
    font-size: var(--text-lg);
    font-weight: 600;
    color: var(--text-primary);
  }

  .card-footer {
    margin-top: auto;
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .run-btn {
    width: 100%;
    justify-content: center;
    padding: 8px 16px;
    font-family: var(--font-display);
    font-size: var(--text-sm);
    letter-spacing: 0.08em;
  }

  .run-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
    box-shadow: none;
  }
</style>
