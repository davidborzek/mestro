# Home Assistant

The Home Assistant integration
[hass-mestro](https://github.com/davidborzek/hass-mestro) controls what
mestro itself does — standby, the displayed view, the VU skin, the backlight
and any `mestro ctl` command. Playback stays with Music Assistant's own Home
Assistant integration.

The player announces itself over mDNS so the integration finds it; see
[mDNS announcement](../development/remote-protocol.md#mdns-announcement).
