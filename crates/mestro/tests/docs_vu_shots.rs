#![allow(clippy::unwrap_used, clippy::expect_used)]
// test harness helpers: a panic fails the test loudly, which is
// exactly what a test wants

//! exports the VU faceplate screenshots the documentation shows
//! (docs/screenshots/vu/*.png), at the 5" panel's size, from the
//! same posed preview renderer the settings thumbnails use. A
//! repo export, not a check; regenerate after touching the
//! built-in skins:
//!
//!   cargo test --test docs_vu_shots -- --ignored

use mestro::config::Config;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use std::rc::Rc;

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

/// the 5" panel
const SIZE: (u32, u32) = (800, 480);

#[test]
#[ignore = "repo export: cargo test --test docs_vu_shots -- --ignored"]
fn exports_the_vu_screenshots_for_the_docs() {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/screenshots/vu");
    std::fs::create_dir_all(&dir).unwrap();

    // a platform context for the component instances; each shot
    // renders onto its own software window (src/vu/preview.rs)
    slint::platform::set_platform(Box::new(Headless {
        window: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
    }))
    .unwrap();

    let nav = mestro::ui::navigation::Navigation::new();
    let palette: Rc<std::cell::RefCell<Option<mestro::ui::palette::ArtworkPalette>>> =
        Rc::new(std::cell::RefCell::new(None));
    let config = Config::default();
    let vui = mestro::vu::wire::Vui::new(&config, &nav, palette);
    for name in mestro::config::VU_BUILTIN_SKINS {
        let Some(png) = vui.preview_png_sized(name, &config, SIZE) else {
            panic!("the {name} shot must render");
        };
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    }
}
