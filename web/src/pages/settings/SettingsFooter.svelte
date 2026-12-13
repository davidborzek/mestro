<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { getLocale, setLocale, t, type Locale } from "../../lib/i18n.svelte";
  import Segmented from "../../components/Segmented.svelte";

  // the version and the app's language, under the overview and the
  // wide layout's sidebar
</script>

<footer>
  <p>{t("settings.footer", { version: device.version })}</p>
  <Segmented
    label={t("info.language")}
    active={[getLocale()]}
    onselect={(locale: Locale) => setLocale(locale)}
    items={[
      { value: "de", label: "Deutsch" },
      { value: "en", label: "English" },
    ]}
  />
</footer>

<style>
  footer {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
  }
  p {
    font: var(--t-small);
    color: var(--mute);
  }
</style>
