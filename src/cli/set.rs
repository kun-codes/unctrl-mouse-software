use clap::Subcommand;
use std::process::ExitCode;

use crate::mouse::store;
use crate::mouse::store::Settings;

use super::{connect, fail};

#[derive(Subcommand)]
pub enum Setting {
    /// Lift-off distance (1mm or 2mm)
    Lift { distance: String },
    /// Motion sync (on or off)
    Sync { state: String },
    /// Jitter reduction (on or off)
    Jitter { state: String },
    /// Deep sleep (on or off)
    Sleep { state: String },
    /// DPI value of one level (level 1 to 6, value multiple of 50)
    Dpi { level: u8, value: u32 },
    /// Polling rate in Hz (125/250/500/1000)
    Poll { rate: u32 },
    /// Set active DPI level (1 to 6)
    Level { level: u8 },
}

pub fn run(setting: Setting) -> ExitCode {
    let mouse = match connect() {
        Ok(mouse) => mouse,
        Err(e) => return fail(e),
    };
    let mut settings = match store::load_settings() {
        Ok(settings) => settings,
        Err(e) => return fail(e),
    };
    let current = match mouse.status() {
        Ok(current) => current,
        Err(e) => return fail(e),
    };
    let mut stage = current.dpi_stage;
    let mut poll = current.polling_rate;
    let what: String;

    let file_owned = match setting {
        Setting::Lift { distance } => {
            settings.lift_off_distance = match distance.as_str() {
                "1mm" => store::LiftOffDistance::MM1,
                "2mm" => store::LiftOffDistance::MM2,
                _ => return fail("lift: expected 1mm or 2mm"),
            };
            what = format!("applied: lift-off distance {distance}");
            true
        }
        Setting::Sync { state } => {
            settings.motion_sync = match on_off(&state) {
                Some(v) => v,
                None => return fail("sync: expected on or off"),
            };
            what = format!("applied: motion sync {state}");
            true
        }
        Setting::Jitter { state } => {
            settings.jitter = match on_off(&state) {
                Some(v) => v,
                None => return fail("jitter: expected on or off"),
            };
            what = format!("applied: jitter {state}");
            true
        }
        Setting::Sleep { state } => {
            settings.deep_sleep = match on_off(&state) {
                Some(v) => v,
                None => return fail("sleep: expected on or off"),
            };
            what = format!("applied: deep sleep {state}");
            true
        }
        Setting::Dpi { level, value } => {
            if !(1..=6).contains(&level) {
                return fail("dpi: level must be 1 to 6");
            }
            settings.dpi_stages[(level - 1) as usize] = value;
            what = format!("applied: dpi level {level} = {value} dpi");
            true
        }
        Setting::Poll { rate } => {
            poll = rate;
            what = format!("applied: polling rate {rate} Hz");
            false
        }
        Setting::Level { level } => {
            if !(1..=6).contains(&level) {
                return fail("level must be 1 to 6");
            }
            stage = level - 1;
            what = format!("applied: active level {level}");
            false
        }
    };

    if file_owned && let Err(e) = store::save_settings(&settings) {
        return fail(e);
    }
    push(&mouse, &settings, stage, poll, what)
}

fn push(
    mouse: &crate::mouse::read_mouse::Mouse,
    settings: &Settings,
    stage: u8,
    poll: u32,
    what: String,
) -> ExitCode {
    match crate::mouse::write_mouse::apply_settings(mouse, settings, stage, poll) {
        Ok(()) => {
            println!("{what}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn on_off(text: &str) -> Option<bool> {
    match text {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}
