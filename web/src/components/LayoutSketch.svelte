<script lang="ts" module>
  export type SketchLayout = "side" | "fullbleed" | "cards" | "list";
  // the fields whose options are drawn, and the values each draws
  export const SKETCHES: Record<string, SketchLayout[]> = {
    "now-playing.layout": ["side", "fullbleed"],
    "hub.layout": ["cards", "list"],
  };
</script>

<script lang="ts">
  // a schematic of a panel layout for the layout pickers: Now
  // Playing (side, fullbleed) and the home screen (cards, list)
  let { layout }: { layout: SketchLayout } = $props();
  const home = $derived(layout === "cards" || layout === "list");
</script>

<svg viewBox="0 0 100 60" aria-hidden="true">
  <defs>
    <linearGradient id="sketch-cover" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="var(--accent-live)" stop-opacity="0.55" />
      <stop offset="1" stop-color="var(--accent-live)" stop-opacity="0.15" />
    </linearGradient>
    <linearGradient id="sketch-scrim" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0.35" stop-color="var(--bg)" stop-opacity="0" />
      <stop offset="1" stop-color="var(--bg)" stop-opacity="0.85" />
    </linearGradient>
  </defs>

  {#if layout === "side"}
    <rect x="4" y="11" width="34" height="34" rx="2" fill="url(#sketch-cover)" />
    <rect class="hi" x="43" y="13" width="30" height="4" rx="2" />
    <rect class="lo" x="43" y="20" width="22" height="3" rx="1.5" />
    <rect class="lo" x="43" y="26" width="17" height="3" rx="1.5" />
    <g class="lo">
      <circle cx="50" cy="40" r="1.8" />
      <circle cx="58" cy="40" r="1.8" />
      <circle cx="75" cy="40" r="1.8" />
      <circle cx="83" cy="40" r="1.8" />
    </g>
    <circle class="hi" cx="66.5" cy="40" r="4" />
  {:else if layout === "fullbleed"}
    <rect x="0" y="0" width="90" height="60" fill="url(#sketch-cover)" />
    <rect x="0" y="0" width="90" height="60" fill="url(#sketch-scrim)" />
    <rect class="hi" x="5" y="32" width="56" height="5" rx="2.5" />
    <rect class="lo" x="5" y="42" width="24" height="3" rx="1.5" />
    <g class="lo">
      <circle cx="52" cy="43.5" r="1.8" />
      <circle cx="59" cy="43.5" r="1.8" />
      <circle cx="74" cy="43.5" r="1.8" />
      <circle cx="81" cy="43.5" r="1.8" />
    </g>
    <circle class="hi" cx="66.5" cy="43.5" r="3.6" />
  {:else}
    <!-- the home screen: the top bar with the playing track, the
         greeting, then the four entries -->
    <rect class="tile" x="4" y="3" width="82" height="7" rx="3.5" />
    <rect x="5.5" y="4.5" width="4" height="4" rx="1" fill="url(#sketch-cover)" />
    <rect class="lo" x="12" y="5.5" width="20" height="2" rx="1" />
    <rect class="hi" x="5" y="15" width="30" height="4" rx="2" />
    <rect class="lo" x="5" y="22" width="18" height="2" rx="1" />
    {#if layout === "cards"}
      {#each [5, 25.5, 46, 66.5] as x (x)}
        <rect class="tile" {x} y="31" width="18.5" height="22" rx="2.5" />
        <circle class="accent" cx={x + 9.25} cy="39.5" r="3" />
        <rect class="lo" x={x + 4.75} y="46" width="9" height="1.8" rx="0.9" />
      {/each}
    {:else}
      {#each [31, 38, 45, 52] as y, i (y)}
        <rect class="lo" x="5" y={y + 1} width="2.5" height="1.6" rx="0.8" />
        <rect
          class={i === 0 ? "hi" : "lo"}
          x="10"
          {y}
          width={[30, 24, 32, 27][i]}
          height="3.6"
          rx="1.8"
        />
        <rect class="rule" x="5" y={y + 5.4} width="80" height="0.6" />
      {/each}
    {/if}
  {/if}

  {#if !home}
    <rect class="track" x="4" y="52" width="82" height="1.6" rx="0.8" />
    <rect class="hi" x="4" y="52" width="33" height="1.6" rx="0.8" />
  {/if}
  <rect class="rail" x="90" y="0" width="10" height="60" />
  <rect class="track" x="90" y="0" width="0.6" height="60" />
  <g class="lo">
    <circle cx="95" cy="9" r="1.5" />
    <circle cx="95" cy="18" r="1.5" />
    <circle cx="95" cy="27" r="1.5" />
    <circle cx="95" cy="51" r="1.5" />
  </g>
</svg>

<style>
  svg {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--bg);
  }
  .hi {
    fill: var(--text);
  }
  .lo {
    fill: var(--mute);
  }
  .track {
    fill: var(--hairline);
  }
  .rail {
    fill: var(--pill);
  }
  .rule {
    fill: var(--mute);
    opacity: 0.45;
  }
  .tile {
    fill: var(--pill);
    stroke: var(--hairline);
    stroke-width: 0.4;
  }
  .accent {
    fill: var(--accent-live);
  }
</style>
