<script lang="ts">
  import { onMount } from "svelte";
  import { socket } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { outputLabel, switchOutput, type AudioSend } from "../../lib/audio";
  import { audioOutputs, refreshAudioOutputs } from "../../lib/audioOutputs.svelte";
  import Icon from "../../components/Icon.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import Sheet from "../../components/Sheet.svelte";

  // the output block of the Audio section: the ALSA playback devices
  // the player offers, the one in use marked. Choosing one makes the
  // device restart squeezelite; a device that cannot start is rolled
  // back by the player and comes back here as the error text.

  const send: AudioSend = (request) => socket.send(request);

  let open = $state(false);
  let switching = $state(false);
  let error = $state("");

  onMount(() => {
    refreshAudioOutputs().catch(
      (cause: unknown) => (error = cause instanceof Error ? cause.message : String(cause)),
    );
  });

  async function pick(id: string) {
    open = false;
    if (audioOutputs.outputs.find((output) => output.current)?.id === id) return;
    switching = true;
    error = "";
    const result = await switchOutput(send, id).catch((cause: unknown) => ({
      outputs: audioOutputs.outputs,
      error: cause instanceof Error ? cause.message : String(cause),
    }));
    audioOutputs.outputs = result.outputs;
    error = result.error;
    switching = false;
  }
</script>

<Group title={t("audio.outputTitle")}>
  {#if !audioOutputs.loaded}
    <p class="muted">{t("audio.loading")}</p>
  {:else if audioOutputs.outputs.length === 0}
    <p class="muted">{t("audio.empty")}</p>
  {:else}
    <ListRow label={t("audio.output")} disabled={switching} onclick={() => (open = true)}>
      {#snippet trailing()}
        <span class="value">
          {#if switching}
            <span class="dot pulse"></span> {t("audio.switching")}
          {:else}
            {outputLabel(audioOutputs.outputs, t("audio.unknown"))}
          {/if}
        </span>
      {/snippet}
    </ListRow>
  {/if}
  {#if error}
    <div class="err" role="alert"><Icon name="alert" size={16} /> {error}</div>
  {/if}
</Group>

<Sheet bind:open title={t("audio.output")}>
  <div class="options">
    {#each audioOutputs.outputs as output (output.id)}
      <button class="option" class:active={output.current} onclick={() => void pick(output.id)}>
        <span class="option-label">{output.name}</span>
        {#if output.current}
          <Icon name="check" size={20} />
        {/if}
      </button>
    {/each}
  </div>
  <p class="hint">{t("audio.hint")}</p>
</Sheet>

<style>
  .muted {
    padding: var(--sp-3) 14px;
    font: var(--t-body);
    color: var(--dim);
  }
  .err {
    padding: var(--sp-3) 14px;
  }
  .value {
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
    font: var(--t-body);
    color: var(--dim);
    text-align: right;
    overflow-wrap: anywhere;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--accent-live);
  }
  .dot.pulse {
    animation: audio-pulse 1.2s ease-in-out infinite;
  }
  @keyframes audio-pulse {
    50% {
      opacity: 0.3;
    }
  }
  .options {
    display: flex;
    flex-direction: column;
  }
  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 48px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font: var(--t-body);
    color: var(--text);
    text-align: left;
  }
  .option.active {
    color: var(--accent-live);
    font-weight: 650;
  }
  .option:active {
    background: var(--pill);
  }
  .hint {
    margin-top: var(--sp-3);
    font: var(--t-small);
    color: var(--dim);
  }
</style>
