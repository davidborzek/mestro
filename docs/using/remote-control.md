# Remote control

- **A USB remote or keyboard works out of the box.** The arrow
  keys step through the VU meters, Space or Enter plays and
  pauses, N or Page Down skips forward, P or Page Up back, + and
  − turn the volume up and down, Escape goes back and Home
  returns to the home screen. Every key can be remapped: [keys
  and commands](../development/remote-control.md).
- **Home Assistant**: the
  [hass-mestro](https://github.com/davidborzek/hass-mestro)
  integration controls what mestro itself does — standby, which
  view the display shows, the VU skin, the backlight, and every
  other command the player understands. Playback stays with
  Music Assistant's own Home Assistant integration. The player
  announces itself on the network, so the integration finds it
  without any address. How it finds it:
  [mDNS announcement](../development/remote-protocol.md#mdns-announcement).
- **Your phone** is the full remote: the installable app
  ([install it](../get-started/install-the-app-on-your-phone.md))
  covers power, the display, every setting and system updates.
