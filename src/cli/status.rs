use std::process::ExitCode;

use crate::mouse::protocol::Transport;
use crate::mouse::store::{self};

use super::{connect, fail};

pub fn run() -> ExitCode {
    let mouse = match connect() {
        Ok(mouse) => mouse,
        Err(e) => return fail(e),
    };
    let settings = match store::load_settings() {
        Ok(settings) => settings,
        Err(e) => return fail(e),
    };
    let status = match mouse.status() {
        Ok(status) => status,
        Err(e) => return fail(e),
    };

    println!("battery:         {}%", status.battery_percentage);
    println!(
        "connection:      {}",
        match status.transport {
            Transport::Wired => "wired",
            Transport::Wireless => "2.4G dongle",
        }
    );
    println!("charging:        {}", charging_text(&status));
    println!();
    println!("polling rate:    {} Hz", status.polling_rate);
    let stage = status.dpi_stage as usize;
    match settings.dpi_stages.get(stage) {
        Some(&dpi) => println!("active level:    {} ({} dpi)", stage + 1, dpi),
        None => println!("active level:    {} (value unknown)", stage + 1),
    }
    println!();
    for (slot, &dpi) in settings.dpi_stages.iter().enumerate() {
        println!("dpi level {}:     {:>5} dpi", slot + 1, dpi);
    }
    println!();
    println!("motion sync:     {}", on_off(settings.motion_sync));
    println!(
        "lift distance:   {}",
        match settings.lift_off_distance {
            store::LiftOffDistance::MM1 => "1 mm",
            store::LiftOffDistance::MM2 => "2 mm",
        }
    );
    println!("deep sleep:      {}", on_off(settings.deep_sleep));
    println!("jitter:          {}", on_off(settings.jitter));
    ExitCode::SUCCESS
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn charging_text(status: &crate::mouse::protocol::Status) -> &'static str {
    match status.charging() {
        crate::mouse::protocol::Charging::Yes => "yes",
        crate::mouse::protocol::Charging::Full => "full",
        crate::mouse::protocol::Charging::Unavailable => "unavailable",
    }
}
