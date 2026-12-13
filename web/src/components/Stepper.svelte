<script lang="ts">
  // a number stepper: − value +, the buttons hold the 44 px hit area
  // while the pill stays compact. The bounds are the caller's.

  let {
    label,
    text,
    canDecrease,
    canIncrease,
    ondecrease,
    onincrease,
  }: {
    label: string;
    text: string;
    canDecrease: boolean;
    canIncrease: boolean;
    ondecrease: () => void;
    onincrease: () => void;
  } = $props();
</script>

<span class="stepper" role="group" aria-label={label}>
  <button class="step" disabled={!canDecrease} aria-label="{label} −" onclick={ondecrease}>
    −
  </button>
  <span class="value" aria-live="polite">{text}</span>
  <button class="step" disabled={!canIncrease} aria-label="{label} +" onclick={onincrease}>
    +
  </button>
</span>

<style>
  .stepper {
    display: inline-flex;
    align-items: center;
    background: var(--surface-2);
    border-radius: var(--r-10);
  }
  .step {
    position: relative;
    width: 30px;
    height: 32px;
    font: var(--t-body);
    color: var(--dim);
  }
  .step::before {
    content: "";
    position: absolute;
    inset: -6px -2px;
  }
  .step:disabled {
    color: var(--mute);
    opacity: 0.45;
  }
  .step:active:not(:disabled) {
    color: var(--text);
  }
  .value {
    min-width: 42px;
    text-align: center;
    font: var(--t-small);
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
</style>
