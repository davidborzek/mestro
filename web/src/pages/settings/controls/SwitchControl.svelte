<script lang="ts">
  // the bool toggle: pill track, the knob slides, accent when on.
  // A real button with role=switch: Space/Enter flip it

  let {
    label,
    value,
    disabled = false,
    onchange,
  }: {
    label: string;
    value: boolean;
    disabled?: boolean;
    onchange: (value: boolean) => void;
  } = $props();
</script>

<button
  class="switch"
  class:on={value}
  role="switch"
  aria-checked={value}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!value)}
>
  <span class="knob" aria-hidden="true"></span>
</button>

<style>
  .switch {
    flex: 0 0 auto;
    width: 44px;
    height: 26px;
    border-radius: 13px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    position: relative;
    transition: background var(--t-press) var(--ease);
  }
  .knob {
    position: absolute;
    left: 2px;
    top: 2px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--dim);
    transition:
      transform var(--t-press) var(--ease),
      background var(--t-press) var(--ease);
  }
  .switch::before {
    content: "";
    position: absolute;
    inset: -9px -4px;
  }
  .switch.on {
    background: var(--accent-live);
    border-color: var(--accent-live);
  }
  .switch.on .knob {
    transform: translateX(18px);
    background: var(--accent-ink);
  }
  .switch:active:not(:disabled) .knob {
    transform: scale(0.92);
  }
  .switch.on:active:not(:disabled) .knob {
    transform: translateX(18px) scale(0.92);
  }
  .switch:disabled {
    opacity: 0.4;
  }
</style>
