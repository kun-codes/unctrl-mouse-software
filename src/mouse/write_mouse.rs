use std::thread;
use std::time::Duration;
use thiserror::Error;

use super::protocol::{DPI_MAX, DPI_MIN, DPI_STEP, PAYLOAD_LENGTH, checksum};
use super::read_mouse::Mouse;
use super::store::Settings;

const FLOW_GAP: Duration = Duration::from_millis(300);
const VERIFY_DELAY: Duration = Duration::from_millis(300);
const VERIFY_READS: usize = 7;
const MAX_APPLIES: usize = 2;

const START_PAYLOAD: [u8; 3] = [0x00, 0xAA, 0x55];
const END_PAYLOAD: [u8; 3] = [0x00, 0xCC, 0x33];

const START_SENDS: usize = 3;
const END_SENDS: usize = 2;
const PAD_STAGE_6_CODE: u16 = 500;
const PAD_STAGE_7_CODE: u16 = 519;

const ADJUSTABLE_DPI_PACKET_ID: u8 = 0x05;
const PADDING_DPI_PACKET_ID: u8 = 0x06;

const LIFT_OFF_1MM_PACKET: u8 = 0x01;
const LIFT_OFF_2MM_PACKET: u8 = 0x02;

#[derive(Debug, Error)]
pub enum Error {
    #[error("hid: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("dpi must be a multiple of 50 between 50 and 26000, got {0}")]
    InvalidDpi(u32),
    #[error("polling rate must be 125/250/500/1000 Hz, got {0}")]
    InvalidPollingRate(u32),
    #[error("DPI stage must be 0..=5, got {0}")]
    InvalidDPIStage(u8),
    #[error("device still reports different settings after {0} applies")]
    VerifyFailed(usize),
}

pub fn apply_settings(
    mouse: &Mouse,
    settings: &Settings,
    stage: u8,
    polling_rate: u32,
) -> Result<(), Error> {
    let divisor = divisor_of(polling_rate)?;
    if stage > 5 {
        return Err(Error::InvalidDPIStage(stage));
    }
    for &dpi in &settings.dpi_stages {
        dpi_code(dpi)?;
    }

    for _attempt in 1..=MAX_APPLIES {
        for _ in 0..START_SENDS {
            mouse.send_payload(&start_payload())?;
            thread::sleep(FLOW_GAP);
        }

        for payload in [
            packet_01(stage, divisor),
            settings_packet(settings),
            adjustable_dpi_packet(settings)?,
            padding_dpi_packet(),
        ] {
            mouse.send_payload(&payload)?;
            thread::sleep(FLOW_GAP);
        }

        for _ in 0..END_SENDS {
            mouse.send_payload(&end_payload())?;
            thread::sleep(FLOW_GAP);
        }

        for _ in 0..VERIFY_READS {
            thread::sleep(VERIFY_DELAY);
            match mouse.status() {
                Ok(st) if st.dpi_stage == stage && st.polling_rate == polling_rate => {
                    return Ok(());
                }
                _ => {}
            }
        }
    }
    Err(Error::VerifyFailed(MAX_APPLIES))
}

fn divisor_of(polling_rate: u32) -> Result<u8, Error> {
    match polling_rate {
        1000 => Ok(1),
        500 => Ok(2),
        250 => Ok(4),
        125 => Ok(8),
        other => Err(Error::InvalidPollingRate(other)),
    }
}

fn dpi_code(dpi: u32) -> Result<u16, Error> {
    if !(DPI_MIN..=DPI_MAX).contains(&dpi) || !dpi.is_multiple_of(DPI_STEP) {
        return Err(Error::InvalidDpi(dpi));
    }
    Ok((dpi / 50 - 1) as u16)
}

fn start_payload() -> [u8; PAYLOAD_LENGTH] {
    fixed_payload(&START_PAYLOAD)
}

fn end_payload() -> [u8; PAYLOAD_LENGTH] {
    fixed_payload(&END_PAYLOAD)
}

fn fixed_payload(prefix: &[u8]) -> [u8; PAYLOAD_LENGTH] {
    let mut payload = [0; PAYLOAD_LENGTH];
    payload[..prefix.len()].copy_from_slice(prefix);
    payload[payload.len() - 1] = checksum(&payload[..payload.len() - 1]);
    payload
}

/// builds sensor/poll/stage frame
fn packet_01(stage: u8, divisor: u8) -> [u8; PAYLOAD_LENGTH] {
    fixed_payload(&[0x01, stage, divisor, 0x06, 0x03, 0x03])
}

fn settings_packet(settings: &Settings) -> [u8; PAYLOAD_LENGTH] {
    fixed_payload(&[
        0x02,
        0x06,
        match settings.lift_off_distance {
            super::store::LiftOffDistance::MM1 => LIFT_OFF_1MM_PACKET,
            super::store::LiftOffDistance::MM2 => LIFT_OFF_2MM_PACKET,
        },
        0x01,
        0x01,
        if settings.deep_sleep { 0x00 } else { 0x01 },
        (settings.jitter as u8) << 1 | (settings.motion_sync as u8),
        0x00,
        0xFF,
        0xFF,
    ])
}

/// builds [0, x_lo, x_hi, y_lo, y_hi] with little endian split of u16
fn dpi_group(code: u16) -> [u8; 5] {
    [
        0x00,
        code as u8,
        (code >> 8) as u8,
        code as u8,
        (code >> 8) as u8,
    ]
}

fn adjustable_dpi_packet(settings: &Settings) -> Result<[u8; PAYLOAD_LENGTH], Error> {
    let mut payload = [0; PAYLOAD_LENGTH];
    payload[0] = ADJUSTABLE_DPI_PACKET_ID;
    for (slot, &dpi) in settings.dpi_stages.iter().enumerate() {
        let code = dpi_code(dpi)?;
        let group_start = 1 + slot * 5;
        payload[group_start..group_start + 5].copy_from_slice(&dpi_group(code));
    }
    payload[payload.len() - 1] = checksum(&payload[..payload.len() - 1]);
    Ok(payload)
}

fn padding_dpi_packet() -> [u8; PAYLOAD_LENGTH] {
    let mut payload = [0; PAYLOAD_LENGTH];
    payload[0] = PADDING_DPI_PACKET_ID;
    let mut group_start = 1;
    for &code in &[PAD_STAGE_6_CODE, PAD_STAGE_7_CODE] {
        payload[group_start..group_start + 5].copy_from_slice(&dpi_group(code));
        group_start += 6;
    }
    payload[payload.len() - 1] = checksum(&payload[..payload.len() - 1]);
    payload
}
