<script lang="ts">
  interface Props {
    size?: 'sm' | 'md' | 'lg';
  }

  let { size = 'sm' }: Props = $props();

  const sizeMap = { sm: '14px', md: '20px', lg: '28px' };
</script>

<span class="ghost-logo" style="font-size: {sizeMap[size]};">
  <span class="ghost">GHOST</span><span class="ops">OPS</span><span class="ver">//SYS</span>
</span>

<style>
  .ghost-logo {
    font-family: var(--font-display);
    font-weight: 900;
    letter-spacing: 0.1em;
    display: inline-flex;
    align-items: baseline;
    gap: 2px;
    user-select: none;
    text-shadow:
      -1px 0 rgba(255, 107, 125, 0.45),
      1px 0 rgba(131, 238, 213, 0.45);
  }

  .ghost {
    color: var(--cp-yellow);
    text-shadow: 0 0 14px rgba(184, 196, 255, 0.45);
  }

  .ops {
    color: var(--cyan);
    text-shadow: 0 0 12px rgba(131, 238, 213, 0.4);
  }

  .ver {
    font-family: var(--font-mono);
    font-size: 0.62em;
    font-weight: 700;
    color: var(--cp-red);
    letter-spacing: 0.08em;
    margin-left: 4px;
    opacity: 0.9;
  }
</style>
