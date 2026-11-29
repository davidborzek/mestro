# Standby

A dim clock (digital, analog or your own face) over
black, the cover or a slideshow of your pictures
([standby faces](../customization/standby-faces.md)). Dims the backlight.

## Background

Behind the clock, standby shows plain black (default), the last
played cover or a slideshow of your own pictures:

```toml
[clock.background]
source = "folder"            # black | cover | folder
dim = 0.6                    # darkening over the image, 0..1
blur = false                 # blurred instead of sharp
folder = "/data/backgrounds" # folder source: jpg/png files
interval = 10                # folder source: minutes per image, 0 = never
```

- **cover** follows the player: a new track brings its cover.
- **folder** picks a random image (never the same one twice in a
  row), decodes and scales it off the UI thread and crossfades
  over about a second. On the kiosk, drop the pictures onto the
  data partition from any PC.
- **dim** keeps the clock readable on bright pictures. Any image
  keeps the backlight busy — `black` stays the night setting.

All of it is editable in Settings → Standby.
