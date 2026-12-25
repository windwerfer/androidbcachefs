// SPDX-License-Identifier: GPL-2.0-only
//! Writes every screen as a PNG file, to look at them without a device: `cargo run -p abfs-ui
//! --example screens -- DIR`, for DIR an existing directory. The font is Ubuntu Light, not the
//! device's.

use std::path::PathBuf;

use abfs_ui::egui::{Context, RawInput, Theme, vec2};
use abfs_ui::{Screens, Shown, texts};
use abfs_ui_sim::{Device, samples};

/// The screens' sizes in points: a phone and a tablet.
const SIZES: [(&str, f32, f32); 2] = [("phone", 360.0, 740.0), ("tablet", 1280.0, 800.0)];
const DENSITY: f32 = 1.5;

/// What is pressed, or the warning asked for, to come to a screen.
#[derive(Clone, Copy)]
enum Way {
    Press(&'static [&'static str]),
    Warn,
}

fn main() -> std::io::Result<()> {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: screens DIR");
        std::process::exit(2);
    };
    let first = Way::Press(&[]);
    let mut screens: Vec<(&str, Shown, Way)> = samples::states()
        .into_iter()
        .map(|(name, shown)| (name, shown, first))
        .collect();
    let mut states = samples::states().into_iter();
    let damaged = states.find(|(name, _)| *name == "damage-found");
    let damaged = damaged.map(|(_, shown)| shown).unwrap_or_default();
    let list = samples::with_list(damaged.clone(), 0, 120);
    screens.extend([
        ("list", list, Way::Press(&[texts::SHOW_LIST])),
        ("settings", damaged.clone(), Way::Press(&[texts::SETTINGS])),
        (
            "settings-full-report",
            damaged.clone(),
            Way::Press(&[texts::SETTINGS, texts::REPORT_FULL]),
        ),
        ("warning", damaged, Way::Warn),
    ]);
    for (size, width, height) in SIZES {
        for (look, theme, text_scale) in [
            ("light", Theme::Light, 1.0),
            ("dark", Theme::Dark, 1.0),
            ("large-text", Theme::Light, 2.0),
        ] {
            for (name, shown, way) in &screens {
                let shown = Shown {
                    text_scale,
                    ..shown.clone()
                };
                let font = epaint_default_fonts::UBUNTU_LIGHT;
                let mut device = Device::new(font, vec2(width, height), DENSITY, theme);
                let mut screens = Screens::default();
                if let Way::Warn = way {
                    screens.warn_unverified();
                }
                let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, &shown);
                if let Way::Press(names) = way {
                    for control in *names {
                        device.press(control, &mut draw);
                    }
                }
                let frame = device.settle(&mut draw);
                let png = device.picture(frame).png();
                std::fs::write(dir.join(format!("{size}-{look}-{name}.png")), png)?;
            }
        }
    }
    println!("the screens are in {}", dir.display());
    Ok(())
}
