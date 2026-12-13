pub const STATE_SIZE: usize = 19;
pub const STATE_VERSION: u8 = 4;
pub const STAGE_BLANK: u8 = 254;
pub const STAGE_NONE: u8 = 255;
pub const FULL_REFRESH_EVERY: u8 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub synced: bool,
    pub has_brew: bool,
    pub display_valid: bool,
    pub rendered_stage: u8,
    pub rendered_battery: u8,
    pub brewed_at: i64,
    pub last_sync_at: i64,
    pub next_sync_at: i64,
    pub fast_refresh_count: u8,
    pub sync_failures: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            synced: false,
            has_brew: false,
            display_valid: false,
            rendered_stage: STAGE_NONE,
            rendered_battery: 0,
            brewed_at: 0,
            last_sync_at: 0,
            next_sync_at: 0,
            fast_refresh_count: 0,
            sync_failures: 0,
        }
    }
}

impl State {
    /// Restore only on deep-sleep wake, never on cold boot or hardware reset.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < STATE_SIZE || &bytes[..2] != b"CC" || bytes[2] != STATE_VERSION {
            return None;
        }
        let timestamp =
            |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as i64;
        Some(Self {
            synced: bytes[3] & 1 != 0,
            has_brew: bytes[3] & 2 != 0,
            display_valid: bytes[3] & 4 != 0,
            rendered_stage: bytes[4],
            brewed_at: timestamp(5),
            last_sync_at: timestamp(9),
            next_sync_at: timestamp(13),
            fast_refresh_count: bytes[17] & 15,
            sync_failures: bytes[17] >> 4,
            rendered_battery: bytes[18],
        })
    }

    /// Byte-for-byte Python <2sBBBIIIBB format, including unsigned timestamp wrapping.
    pub fn encode(&self) -> [u8; STATE_SIZE] {
        let mut bytes = [0; STATE_SIZE];
        bytes[..2].copy_from_slice(b"CC");
        bytes[2] = STATE_VERSION;
        bytes[3] =
            self.synced as u8 | ((self.has_brew as u8) << 1) | ((self.display_valid as u8) << 2);
        bytes[4] = self.rendered_stage;
        for (offset, timestamp) in [
            (5, self.brewed_at),
            (9, self.last_sync_at),
            (13, self.next_sync_at),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&(timestamp.max(0) as u32).to_le_bytes());
        }
        bytes[17] = ((self.sync_failures & 15) << 4) | (self.fast_refresh_count & 15);
        bytes[18] = self.rendered_battery;
        bytes
    }
}
