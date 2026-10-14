use super::protocol::{
    FRAME_LENGTH, PAYLOAD_LENGTH, PID_WIRED, PID_WIRELESS, Status, VENDOR_ID, VENDOR_USAGE_PAGE,
    battery_query, frame, parse_status,
};
use hidapi::{HidApi, HidDevice};
use thiserror::Error;

const READ_TIMEOUT_MS: i32 = 100;
const MAX_READS: usize = 8;

#[derive(Debug, Error)]
pub enum Error {
    #[error("hidapi: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("mouse did not answer the status query after {0} reads")]
    NoReply(usize),
    #[error(
        "no mouse found (0738:{PID_WIRED:04x} wired or 0738:{PID_WIRELESS:04x} dongle, usage page {VENDOR_USAGE_PAGE:04x})"
    )]
    NotFound,
}

pub struct Mouse {
    device: HidDevice,
    pid: u16,
}

impl Mouse {
    pub fn is_wired(&self) -> bool {
        self.pid == PID_WIRED
    }
}

impl Mouse {
    pub fn status(&self) -> Result<Status, Error> {
        self.device.write(&frame(&battery_query()))?;

        let mut buf = [0; FRAME_LENGTH];
        for _ in 1..=MAX_READS {
            let bytes_read = self.device.read_timeout(&mut buf, READ_TIMEOUT_MS)?;
            if let Some(status) = parse_status(&buf[..bytes_read]) {
                return Ok(status);
            }
        }
        Err(Error::NoReply(MAX_READS))
    }

    pub fn send_payload(&self, payload: &[u8; PAYLOAD_LENGTH]) -> Result<usize, hidapi::HidError> {
        let written = self.device.write(&frame(payload))?;
        self.drain_echo();
        Ok(written)
    }

    fn drain_echo(&self) {
        let mut buf = [0; FRAME_LENGTH];
        for _ in 0..3 {
            match self.device.read_timeout(&mut buf, 20) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    fn from_info(info: &hidapi::DeviceInfo, api: &HidApi) -> Result<Self, Error> {
        Ok(Mouse {
            device: info.open_device(api)?,
            pid: info.product_id(),
        })
    }
}

pub fn open_all(api: &HidApi) -> Result<Vec<Mouse>, Error> {
    let mut infos: Vec<hidapi::DeviceInfo> = api
        .device_list()
        .filter(|device| {
            device.vendor_id() == VENDOR_ID
                && (device.product_id() == PID_WIRED || device.product_id() == PID_WIRELESS)
                && device.usage_page() == VENDOR_USAGE_PAGE
        })
        .cloned()
        .collect();
    infos.sort_by_key(|device| (device.product_id() != PID_WIRED) as u8);

    infos
        .iter()
        .map(|info| Mouse::from_info(info, api))
        .collect()
}

pub fn open(api: &HidApi) -> Result<Mouse, Error> {
    open_all(api)?.into_iter().next().ok_or(Error::NotFound)
}
