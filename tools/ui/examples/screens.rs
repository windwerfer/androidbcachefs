// SPDX-License-Identifier: GPL-2.0-only
//! Writes every screen as a PNG file, to look at them without a device: `cargo run -p abfs-ui
//! --example screens -- DIR`, for DIR an existing directory. The font is Ubuntu Light, not the
//! device's.

use std::path::PathBuf;

use abfs_ui::egui::{Context, RawInput, Theme, Vec2, vec2};
use abfs_ui::{Action, Screens, Shown, Warning, texts};
use abfs_ui_sim::{Device, samples};

/// Of a phone and a tablet, in points.
const PHONE: Vec2 = vec2(360.0, 740.0);
const TABLET: Vec2 = vec2(1280.0, 800.0);
const DENSITY: f32 = 1.5;

/// What is pressed, or the warning asked for, to come to a screen; a report to be read is a sample.
#[derive(Clone, Copy)]
enum Way {
    Press(&'static [&'static str]),
    Warn(Warning),
}

/// A name, what is shown and the way to it.
type Screen = (&'static str, Shown, Way);

fn main() -> std::io::Result<()> {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: screens DIR");
        std::process::exit(2);
    };
    let states = samples::states();
    let damaged = states.iter().find(|(name, _)| *name == "damage-found");
    let damaged = damaged.map(|(_, shown)| shown.clone()).unwrap_or_default();
    let first = Way::Press(&[]);
    let states: Vec<Screen> = states
        .into_iter()
        .map(|(name, shown)| (name, shown, first))
        .collect();
    let list = samples::with_list(damaged.clone(), 0, 120);
    // One of each kind, for the other looks and sizes.
    let each: [Screen; 7] = [
        ("damaged-disk", damaged.clone(), first),
        ("list", list, Way::Press(&[texts::SHOW_LIST])),
        ("settings", damaged.clone(), Way::Press(&[texts::SETTINGS])),
        (
            "settings-full-report",
            damaged.clone(),
            Way::Press(&[texts::SETTINGS, texts::REPORT_FULL]),
        ),
        (
            "report",
            damaged.clone(),
            Way::Press(&[texts::SETTINGS, texts::REPORT_FULL, texts::READ]),
        ),
        ("warning", damaged.clone(), Way::Warn(Warning::Unverified)),
        ("warning-unchecked", damaged, Way::Warn(Warning::Unchecked)),
    ];
    for (of, screens, size, theme, text_scale) in [
        ("phone-light", &states[..], PHONE, Theme::Light, 1.0),
        ("phone-light", &each[..], PHONE, Theme::Light, 1.0),
        ("phone-dark", &each[..], PHONE, Theme::Dark, 1.0),
        ("phone-large-text", &each[..], PHONE, Theme::Light, 2.0),
        ("tablet-light", &each[..], TABLET, Theme::Light, 1.0),
    ] {
        for (name, shown, way) in screens {
            let shown = Shown {
                text_scale,
                ..shown.clone()
            };
            let png = picture(&shown, *way, size, theme);
            std::fs::write(dir.join(format!("{of}-{name}.png")), png)?;
        }
    }
    println!("the screens are in {}", dir.display());
    Ok(())
}

/// The screen to which @way leads, as a PNG file.
fn picture(shown: &Shown, way: Way, size: Vec2, theme: Theme) -> Vec<u8> {
    let font = epaint_default_fonts::UBUNTU_LIGHT;
    let mut device = Device::new(font, size, DENSITY, theme);
    let mut screens = Screens::default();
    if let Way::Warn(which) = way {
        screens.warn_unverified(which);
    }
    let mut draw = |ctx: &Context, input: RawInput| {
        let (output, action) = screens.frame(ctx, input, shown);
        if let Some(Action::Read(form)) = action {
            screens.read(form, samples::report(8 << 10).into());
        }
        (output, action)
    };
    if let Way::Press(names) = way {
        for name in names {
            device.press(name, &mut draw);
        }
    }
    let frame = device.settle(&mut draw);
    device.picture(frame).png()
}
