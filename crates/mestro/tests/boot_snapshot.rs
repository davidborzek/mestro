#![allow(clippy::unwrap_used, clippy::expect_used)]
// test harness helpers: a panic fails the test loudly, which is
// exactly what a test wants

//! The boot screen takes over from the psplash boot splash
//! (image/board/mestro/rpi4/splash.png) and must show the logo at
//! the same place, or the hand over jumps. Both render the same
//! lockup (docs/brand): this compares where the amber ink sits.
//!
//! Also writes the boot screen for visual review when
//! MESTRO_SNAPSHOT_DIR is set.

use mestro::Mestro;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::ComponentHandle;
use std::rc::Rc;

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

/// the 5" kiosk panel, at the scale the player runs it with
const W: u32 = 800;
const H: u32 = 480;
const SCALE: f32 = 1.5;

/// the bounding box of the bright (logo) pixels: x0, y0, x1, y1
fn ink_box(image: &image::RgbImage) -> (u32, u32, u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in image.enumerate_pixels() {
        // the amber of the mark and the word, not the dark ground
        // nor the dim status line under the logo
        if p[0] > 120 && p[1] > 80 && y < H * 3 / 5 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    (x0, y0, x1, y1)
}

#[test]
fn the_boot_screen_shows_the_splash_logo_in_the_same_place() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(slint::PhysicalSize::new(W, H));
    window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    slint::platform::set_platform(Box::new(Headless {
        window: window.clone(),
    }))
    .unwrap();

    let ui = Mestro::new().unwrap();
    ui.set_startup_phase(1);
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(W, H);
    window.draw_if_needed(|renderer| {
        renderer.render(buffer.make_mut_slice(), W as usize);
    });
    let boot = image::RgbImage::from_raw(W, H, buffer.as_bytes().to_vec()).unwrap();
    if let Ok(dir) = std::env::var("MESTRO_SNAPSHOT_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        boot.save(std::path::Path::new(&dir).join("boot.png"))
            .unwrap();
    }

    let splash_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../image/board/mestro/rpi4/splash.png"
    );
    let splash = image::open(splash_path).unwrap().to_rgb8();
    assert_eq!(splash.dimensions(), (W, H), "the splash fills the panel");

    let (a, b) = (ink_box(&splash), ink_box(&boot));
    let off = |p: u32, q: u32| p.abs_diff(q);
    assert!(
        off(a.0, b.0) <= 3 && off(a.1, b.1) <= 3 && off(a.2, b.2) <= 3 && off(a.3, b.3) <= 3,
        "the boot screen's logo {b:?} must sit where the splash's does {a:?}"
    );
}
