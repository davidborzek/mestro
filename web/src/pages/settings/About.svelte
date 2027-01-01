<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import { buildInfo, REPO_SLUG, REPO_URL } from "../../lib/versionLink";

  // the About page: the player's version and name. Updates live on
  // their own page, diagnostics on the Advanced one, the app's
  // language in the settings list itself.

  const playerName = $derived(remoteState.player.name || device.configPlayer);
  // the short version links its release, the build its commit
  const info = $derived(buildInfo(device.version));
</script>

<section class="card">
  <h2>{t("info.section")}</h2>
  <dl>
    <div class="line">
      <dt>{t("info.version")}</dt>
      <dd>
        {#if info.releaseHref}
          <a class="ext" href={info.releaseHref} target="_blank" rel="noopener">
            <Icon name="github" size={16} />
            {info.version}
          </a>
        {:else}
          {info.version}
        {/if}
      </dd>
    </div>
    {#if info.build}
      <div class="line">
        <dt>{t("info.build")}</dt>
        <dd>
          {#if info.commitHref}
            <a class="ext mono" href={info.commitHref} target="_blank" rel="noopener">
              <Icon name="github" size={16} />
              {info.build}
            </a>
          {:else}
            <span class="mono">{info.build}</span>
          {/if}
        </dd>
      </div>
    {/if}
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
  .mono {
    font-family: ui-monospace, monospace;
    font-size: 13px;
  }
  .ext :global(svg) {
    flex: 0 0 auto;
  }
</style>
