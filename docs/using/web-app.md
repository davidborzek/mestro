# The web app

An installable app (add it to your home
screen) for what Music Assistant does not cover: the player's power,
what the display shows, the VU skin, the backlight, every device
setting, system updates. How the pairing works and what it can do:
[the web protocol reference](../development/remote-protocol.md#auth-model).

## Installing on a phone

- **Android/Chrome:** open the pairing URL once, sign in to the
  Wi-Fi landing page if needed, then *Add to Home screen* /
  *Install app*. Chrome allows installs over plain `http` on LAN
  addresses but shows no lock icon; a service worker (offline
  cache) is **not** registered — mestro deliberately ships none,
  because `http://<lan-ip>` is not a secure context and SWs would
  be ignored anyway.
- **iOS/Safari:** open the URL, *Share → Add to Home Screen*.
  iOS installs PWAs from Safari regardless of the scheme; the
  app opens full-screen via the `apple-mobile-web-app-*` metas
  and keeps the pairing cookie in its own storage partition.
- The cookie survives restarts of mestro and the phone (1 year,
  bound to the PIN — a new PIN file invalidates it).
- **HTTPS limits:** what needs a secure context (service worker,
  `MediaSession`, persistent storage) is unavailable over plain
  HTTP. For a locked-down deployment, put mestro behind a
  **reverse proxy with TLS** (e.g. Caddy/nginx on the LAN, or a
  VPN with a DNS name): forward `/` (assets), `/ws` (with
  `Upgrade`/`Connection` headers) and `/cover`; add
  `X-Forwarded-Proto` handling is not needed — mestro only builds
  `http://` URLs for the QR code. Do not expose the port to the
  internet: the protocol has no TLS and no rate limit beyond
  `/pair`.
