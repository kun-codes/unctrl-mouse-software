use super::protocol::{PID_WIRED, PID_WIRELESS, Status, VENDOR_ID};
use super::read_mouse;
use super::read_mouse::Mouse;
use hidapi::HidApi;
use std::ffi::OsStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type SharedMouse = Arc<Mutex<Slots>>;

#[derive(Default)]
pub struct Slots {
    wired: Option<Mouse>,
    wireless: Option<Mouse>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] read_mouse::Error),
    #[error(transparent)]
    Hid(#[from] hidapi::HidError),
    #[error("{0}")]
    Write(#[from] super::write_mouse::Error),
}

const HANDOVER_ROUNDS: usize = 3;
const HANDOVER_PAUSE: Duration = Duration::from_millis(1500);

const SETTLE_PAUSE: Duration = Duration::from_millis(200);
const SETTLE_STEPS: usize = 10;

/// Reads the connection's live status (spec §5/§9.8): the status bytes lag one
/// apply, and a mouse crossing transports (cable pulled) briefly reports 0% on
/// the dongle before its config path settles. Retry and settle on the device.
pub fn refresh(mouse: &SharedMouse) -> Result<Status, Error> {
    let mut last_error = session_error_not_found();
    for _ in 1..=HANDOVER_ROUNDS {
        match refresh_once(mouse) {
            Ok(status) => return Ok(status),
            Err(error) => {
                last_error = error;
                std::thread::sleep(HANDOVER_PAUSE);
            }
        }
    }
    Err(last_error)
}

fn session_error_not_found() -> Error {
    Error::Read(read_mouse::Error::NotFound)
}

fn refresh_once(slots: &SharedMouse) -> Result<Status, Error> {
    ensure_devices(slots)?;

    let slots = slots.lock().unwrap();
    let wired = slots.wired.as_ref().and_then(|mouse| mouse.status().ok());
    let wireless = slots
        .wireless
        .as_ref()
        .and_then(|mouse| mouse.status().ok());

    for status in [wired, wireless] {
        if let Some(status) = status
            && status.battery_percentage > 0
        {
            return Ok(status);
        }
    }
    wired
        .or(wireless)
        .ok_or(Error::Read(read_mouse::Error::NotFound))
}

fn ensure_devices(slots: &SharedMouse) -> Result<(), Error> {
    let mut slots = slots.lock().unwrap();
    let alive = |mouse: &Option<Mouse>| matches!(mouse, Some(mouse) if mouse.status().is_ok());
    let wired_dead = !alive(&slots.wired);
    let wireless_dead = !alive(&slots.wireless);
    if !wired_dead && !wireless_dead {
        return Ok(());
    }
    let api = HidApi::new()?;
    for mouse in read_mouse::open_all(&api)? {
        if mouse.is_wired() {
            if wired_dead {
                slots.wired = Some(mouse);
            }
        } else if wireless_dead {
            slots.wireless = Some(mouse);
        } else {
            drop(mouse);
        }
    }
    if wired_dead && !alive(&slots.wired) {
        slots.wired = None;
    }
    if wireless_dead && !alive(&slots.wireless) {
        slots.wireless = None;
    }
    Ok(())
}

pub fn apply(
    mouse: &SharedMouse,
    settings: &super::store::Settings,
    stage: u8,
    polling_rate: u32,
) -> Result<Status, Error> {
    ensure_devices(mouse)?;
    let slots = mouse.lock().unwrap();
    let wired_live = slots
        .wired
        .as_ref()
        .map(|mouse| {
            mouse
                .status()
                .is_ok_and(|status| status.battery_percentage > 0)
        })
        .unwrap_or(false);
    let mouse = if wired_live {
        slots.wired.as_ref().unwrap()
    } else {
        slots.wireless.as_ref().ok_or(read_mouse::Error::NotFound)?
    };
    super::write_mouse::apply_settings(mouse, settings, stage, polling_rate)?;
    settled_status(mouse)
}

fn settled_status(mouse: &Mouse) -> Result<Status, Error> {
    let mut previous = mouse.status()?;
    for _ in 0..SETTLE_STEPS {
        std::thread::sleep(SETTLE_PAUSE);
        let current = mouse.status()?;
        if current.polling_rate == previous.polling_rate && current.battery_percentage != 0 {
            return Ok(current);
        }
        previous = current;
    }
    Ok(previous)
}

pub fn devpath_matches(devpath: &OsStr) -> bool {
    let path = devpath.to_string_lossy().to_ascii_lowercase();
    let hex = |value: u16| format!("{value:04x}");
    path.contains(&hex(VENDOR_ID))
        && (path.contains(&hex(PID_WIRED)) || path.contains(&hex(PID_WIRELESS)))
}
