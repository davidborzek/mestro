# Remote control

USB remotes and keyboards, `mestro ctl`, and a
WebSocket channel on the LAN.

USB remotes and keyboards send keys; mestro maps them to commands. The
defaults and how to override single keys are under
[`[keyboard]`](../configuration/settings.md#keyboard) in the configuration.
`mestro ctl <command>` sends a command to the running instance
([command line](../configuration/settings.md#environment-and-command-line)).
The WebSocket channel is the
[web protocol](../development/remote-protocol.md).
