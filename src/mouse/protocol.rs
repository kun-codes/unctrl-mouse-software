pub const VENDOR_ID: u16 = 0x0738;
pub const PID_WIRELESS: u16 = 0xA0AF;
pub const PID_WIRED: u16 = 0xA09F;

pub const VENDOR_USAGE_PAGE: u16 = 0xFF00;
const REPORT_ID: u8 = 0x00;

pub const PAYLOAD_LENGTH: usize = 32;
pub const FRAME_LENGTH: usize = PAYLOAD_LENGTH + 1;

/// replies start with these 4 bytes
const REPLY_SIGNATURE: [u8; 4] = [0x0A, 0xAA, 0xFF, 0xDD];
/// replies will have these 3 bytes at payload offset 8. echoes will have 0s here
const TAIL_CONSTANTS: [u8; 3] = [0x06, 0x03, 0x03];

const MODE_WIRELESS: u8 = 0x01;
const MODE_WIRED: u8 = 0x44;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Transport {
    Wireless,
    Wired,
}

#[derive(Debug)]
pub struct Status {
    pub battery_percentage: u8,
    pub transport: Transport,
    pub dpi_stage: u8,
    pub polling_rate: u32,
}

#[derive(Debug, PartialEq)]
pub enum Charging {
    /// wired mode and battery below 100% means that mouse is being charged
    Yes,
    /// wired mode at full battery
    Full,
    /// wireless mode means cannot say as mouse doesn't report it back
    Unavailable,
}

impl Status {
    pub fn charging(&self) -> Charging {
        match self.transport {
            Transport::Wireless => Charging::Unavailable,
            Transport::Wired if self.battery_percentage >= 100 => Charging::Full,
            Transport::Wired => Charging::Yes,
        }
    }
}

impl Status {
    pub fn is_online(&self) -> bool {
        self.battery_percentage != 0
    }

    /// mouse doesn't report if mouse is charging in wireless mode
    /// although we can infer that mouse is getting charged in wired mode
    pub fn is_charging(&self) -> bool {
        self.transport == Transport::Wired && self.battery_percentage < 100
    }
}

/// returns 1's complement of the sum of first 31 bytes. This goes at offset 31 of the payload
pub fn checksum(bytes: &[u8]) -> u8 {
    let mut sum: u8 = 0;

    for &byte in bytes {
        sum = sum.wrapping_add(byte);
    }
    !sum
}

pub fn battery_query() -> [u8; PAYLOAD_LENGTH] {
    let mut payload = [0; PAYLOAD_LENGTH];
    payload[..REPLY_SIGNATURE.len()].copy_from_slice(&REPLY_SIGNATURE);
    payload[PAYLOAD_LENGTH - 1] = checksum(&payload[..PAYLOAD_LENGTH - 1]);

    payload
}

// wraps a payload for writing to mouse
pub fn frame(payload: &[u8; PAYLOAD_LENGTH]) -> [u8; FRAME_LENGTH] {
    let mut bytes = [0; FRAME_LENGTH];
    bytes[0] = REPORT_ID;
    bytes[1..].copy_from_slice(payload);
    bytes
}

pub fn parse_status(reply: &[u8]) -> Option<Status> {
    if reply.len() < 11 || !reply.starts_with(&REPLY_SIGNATURE) {
        return None;
    }
    // if this is an echo then return None
    if reply[8..11] != TAIL_CONSTANTS {
        return None;
    }

    let transport = match reply[5] {
        MODE_WIRELESS => Transport::Wireless,
        MODE_WIRED => Transport::Wired,
        _ => return None,
    };

    let polling_rate_divisor = reply[7];
    if polling_rate_divisor == 0 {
        return None;
    }

    Some(Status {
        battery_percentage: reply[4],
        transport,
        dpi_stage: reply[6],
        polling_rate: 1000 / (polling_rate_divisor as u32),
    })
}
