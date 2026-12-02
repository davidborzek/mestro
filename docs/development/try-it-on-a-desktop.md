# Try it on a desktop

mestro runs on any Linux desktop for trying it out.

The binary embeds the web app at compile time — build it first
(`bun` comes with the nix dev shell):

```sh
cd web && bun install && bun run build

# nix dev shell (NixOS/nix): Rust, bun and the build deps
nix develop -c cargo run -p mestro -- --kiosk

# or plain cargo, when your system provides Rust and the build deps
cd .. && cargo run -p mestro -- --kiosk
```

`--kiosk` opens a window the size of a 5" panel. On first start
mestro shows the setup QR code — or set the server directly:

```sh
MESTRO_MA_URL=ws://my-ma-server:8095/ws cargo run -p mestro -- --kiosk
```

`--mock` shows a fake playing track without any server.
