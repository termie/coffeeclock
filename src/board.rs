use crate::{Config, RefreshMode, STATE_SIZE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Front left, GPIO15, active low with pull-up.
    Set,
    /// Front right, GPIO11, active low with pull-up.
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeCause {
    /// Includes hardware reset: retained application state must be discarded.
    ColdBoot,
    Timer,
    Button(Button),
    /// Other genuine deep-sleep sources still permit RTC state restoration.
    OtherDeepSleep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupStatus {
    MissingWifi,
    InvalidTimezone,
    WaitingForTime,
}

impl StartupStatus {
    pub fn text(self) -> &'static str {
        match self {
            Self::MissingWifi => "Set Wi-Fi in settings.toml",
            Self::InvalidTimezone => "Check TZ in settings.toml",
            Self::WaitingForTime => "Waiting for network time",
        }
    }
    pub fn scale(self) -> u8 {
        if self == Self::WaitingForTime {
            2
        } else {
            1
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Idle,
    Brewed { time: String, freshness: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderRequest {
    pub screen: Screen,
    /// Low seven bits: battery footer band; bit seven: idle recharge prompt.
    pub battery: u8,
    pub mode: RefreshMode,
    /// Only true for fast mode, after a valid display and fewer than ten fast draws.
    pub use_fast: bool,
    pub ignore_button_until_release: Option<Button>,
}

/// Synchronous hardware boundary. The core owns all application scheduling.
/// Implementations must never initialize Wi-Fi merely to construct the board.
pub trait Board {
    type Error;

    /// Decode latched wake status, not current pin levels. Simultaneous outer
    /// buttons resolve to Reset (GPIO11), matching CircuitPython's pin ordering.
    fn wake_cause(&self) -> WakeCause;
    fn read_persistent(&mut self) -> Result<[u8; STATE_SIZE], Self::Error>;
    fn write_persistent(&mut self, bytes: &[u8; STATE_SIZE]) -> Result<(), Self::Error>;
    /// UTC Unix seconds. ESP-IDF must use its RTC-backed, 64-bit system clock.
    fn wall_time(&self) -> i64;
    /// Bounded Wi-Fi/NTP operation; on success set the wall clock before returning.
    /// MUST disable Wi-Fi on every exit, including failures. No ongoing SNTP task.
    fn sync_clock(&mut self, ssid: &str, password: &str) -> Result<(), Self::Error>;
    /// Calibrated cell voltage (after divider x2); unavailable readings return None.
    fn battery_voltage(&mut self) -> Option<f64>;
    /// Complete the refresh before returning. Return the latest press seen while
    /// busy, ignoring a held triggering button until release; middle buttons do nothing.
    /// The adapter owns exact 296x128 Python UI/font layout and SSD1680 waveforms.
    /// Idle uses RECHARGE ME (scale 4) when battery bit 7 is set, otherwise the
    /// configured idle title (scale 6). Recharge must never replace a brewed screen.
    /// Preserve hints at x=24/243 and the footer text "battery < N%".
    /// Standard mode uses the board's stock waveform, not monochrome full refresh.
    fn render(
        &mut self,
        request: &RenderRequest,
        config: &Config,
    ) -> Result<Option<Button>, Self::Error>;
    /// Full/non-fast status draw with hidden footer; discard captured button events.
    fn startup_status(&mut self, status: StartupStatus, config: &Config)
        -> Result<(), Self::Error>;
    /// Wait for both outer buttons to release, bounded by this many seconds.
    fn wait_for_buttons_released(&mut self, timeout_seconds: u32) -> Result<(), Self::Error>;
    /// Enable timer AND both independent active-low, pull-up outer button wakes.
    /// Real hardware never returns; a host adapter may return to inspect the result.
    fn sleep(&mut self, seconds: u64) -> Result<(), Self::Error>;
    /// Must not block without a serial reader. Never supplied credential values.
    fn log(&mut self, _message: &str) {}
}
