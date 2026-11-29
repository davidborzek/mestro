# VU meters

Analog faceplates, a spectrum analyzer, an inline
LED meter; fed from squeezelite. Custom faceplates are a manifest
plus SVG art ([VU skins](../customization/vu-skins.md)).

## The cycle

`[vu] cycle` entries accept built-in names and skin names
alike; swiping the faceplate cycles through them.

```toml
[vu]
cycle = ["night", "spectrum"]
rail-autohide = 15   # hide the nav rail on the faceplate after N idle
                     # seconds (a tap brings it back, a swipe only
                     # switches the faceplate; the plate takes the full
                     # width); 0 = always shown
```
