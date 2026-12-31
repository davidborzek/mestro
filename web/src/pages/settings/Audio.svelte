<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { settingsStore } from "../../lib/settings.svelte";
  import { audioTextFields } from "../../lib/audio";
  import AudioOutput from "./AudioOutput.svelte";
  import FieldRow from "./controls/FieldRow.svelte";

  // the hand-built Audio section: the output picker (the device's
  // list, it writes the audio.output setting) and a card with the
  // schema's other audio fields (name, server)
  const fields = $derived(audioTextFields(settingsStore.schema));
</script>

<AudioOutput />

{#if fields.length > 0}
  <!-- these fields configure squeezelite, the player's audio
       engine that Music Assistant streams to -->
  <section class="card">
    <h2>{t("audio.engineTitle")}</h2>
    <p class="lead">{t("audio.engineLead")}</p>
    {#each fields as field (field.key)}
      <FieldRow {field} />
    {/each}
  </section>
{/if}

<style>
  .lead {
    font-size: 13px;
    line-height: 1.45;
    color: var(--dim);
  }
</style>
