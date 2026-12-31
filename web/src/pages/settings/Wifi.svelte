<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { wifiFacts } from "../../lib/systemFacts.svelte";
  import { navigate } from "../../lib/router.svelte";
  import Icon from "../../components/Icon.svelte";

  // the Wi-Fi page (the group row's summary shows the same ssid):
  // the network the player is on and the trip to the setup page
  // that changes it. The facts live in lib/systemFacts.
</script>

<section class="card">
  <dl>
    <div class="line">
      <dt>{t("wifi.title")}</dt>
      <dd>{wifiFacts.ssid || "—"}</dd>
    </div>
  </dl>
  <button class="changerow" onclick={() => navigate("/setup/wifi")}>
    {t("wifi.change")}
    <Icon name="chevronRight" size={18} />
  </button>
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
    text-align: right;
    overflow-wrap: anywhere;
  }
  .changerow {
    min-height: 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--hairline);
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
  }
  .changerow :global(svg) {
    color: var(--mute);
  }
</style>
