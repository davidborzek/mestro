# WiFi setup (hotspot)

mestro owns the radio (feature `wifi-setup`, `crates/mestro-os/src/wifi/`):
without a usable `wpa_supplicant.conf` — or after 60 s without a
route on a configured player — it runs wpa_supplicant in AP mode
as the open hotspot `mestro-XXXX` (last four hex digits of the
MAC) on `10.42.0.1/24`, with dnsmasq for DHCP, a wildcard DNS
(every name resolves to the player, `mestro.setup` included) and
the RFC 8910 captive-portal option. Phones open the setup page by
themselves — the web endpoint runs on port 80 in the image
(`MESTRO_REMOTE_PORT=80` in S50mestro), so `mestro.setup` and the
portal URI carry no port. A fallback hotspot retries the saved
network every two minutes (never while a phone is connected to
it); a hotspot that cannot start falls back to the last working
network. The addresses are configurable in `[wifi]`
([configuration](../configuration/settings.md)).

The image ships `regulatory.db` (wireless-regdb) — without it the
kernel stays on the passive world regdom `00` and 5 GHz stays
restricted. mestro switches wifi power save off by default
(brcmfmac's default on state costs ~300 ms latency spikes and
stream reconnects) and re-applies it after every association. A
country pins the regdom via the config file
`/data/config/mestro/config.toml` (the data FAT — editable on any
OS):

```toml
[wifi]
power-save = false
# country = "DE"
```
