<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import { REPO_SLUG, REPO_URL, versionLink } from "../../lib/versionLink";

  // the About page: the player's version and name. Updates live on
  // their own page, diagnostics on the Advanced one, the app's
  // language in the settings list itself.

  const playerName = $derived(remoteState.player.name || device.configPlayer);
  // the exact build on GitHub, when the version names one
  const buildHref = $derived(versionLink(device.version));
</script>

<section class="card">
  <h2>{t("info.section")}</h2>
  <dl>
    <div class="line">
      <dt>{t("info.version")}</dt>
      <dd>
        {#if buildHref}
          <a class="ext" href={buildHref} target="_blank" rel="noopener">
            <Icon name="github" size={16} />
            {device.version}
          </a>
        {:else}
          {device.version}
        {/if}
      </dd>
    </div>
    {#if playerName}
      <div class="line">
        <dt>{t("info.player")}</dt>
        <dd>{playerName}</dd>
      </div>
    {/if}
    <div class="line">
      <dt>{t("info.sourceCode")}</dt>
      <dd>
        <a class="ext" href={REPO_URL} target="_blank" rel="noopener">
          <Icon name="github" size={16} />
          {REPO_SLUG}
        </a>
      </dd>
    </div>
  </dl>
</section>

<style>
  dl {
    display: flex;
    flex-direction: column;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 44px;
  }
  dt {
    font-size: 15px;
    color: var(--dim);
  }
  dd {
    font-size: 15px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .ext {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--accent-live);
  }
  .ext :global(svg) {
    flex: 0 0 auto;
  }
</style>
