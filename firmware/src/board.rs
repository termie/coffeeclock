use crate::display::{self, DisplayIo, Frame};
use coffeeclock_core::{
    Board, Button, Config, RefreshMode, RenderRequest, StartupStatus, WakeCause, STATE_SIZE,
};
use std::ffi::{c_char, CString};

extern "C" {
    fn cc_init() -> i32;
    fn cc_wake() -> i32;
    fn cc_read_state(out: *mut u8);
    fn cc_write_state(bytes: *const u8);
    fn cc_time() -> i64;
    fn cc_millis() -> i64;
    fn cc_delay(ms: u32);
    fn cc_buttons() -> i32;
    fn cc_busy() -> i32;
    fn cc_settings(out: *mut u8, length: *mut usize) -> i32;
    fn cc_sync(ssid: *const c_char, password: *const c_char) -> i32;
    fn cc_battery_mv() -> i32;
    fn cc_display_init() -> i32;
    fn cc_display_reset() -> i32;
    fn cc_command(command: u8, data: *const u8, length: usize) -> i32;
    fn cc_sleep(seconds: u64) -> i32;
    fn cc_keys_begin() -> i32;
    fn cc_keys_next() -> i32;
    fn cc_keys_end() -> i32;
}
fn check(code: i32) -> Result<(), i32> {
    if code == 0 {
        Ok(())
    } else {
        Err(code)
    }
}

pub struct MagTag {
    offset: Option<u8>,
    last_refresh: Option<i64>,
}
impl MagTag {
    pub fn new() -> Result<Self, i32> {
        unsafe {
            check(cc_init())?;
        }
        Ok(Self {
            offset: None,
            last_refresh: None,
        })
    }
    pub fn config(&mut self) -> Result<Config, i32> {
        // Bound the untrusted settings partition before allocating/parsing.
        let mut length = 0;
        let result = unsafe { cc_settings(std::ptr::null_mut(), &mut length) };
        // Missing/unprovisioned NVS: show the core's existing Wi-Fi setup message.
        if matches!(result, 0x1102 | 0x110f) {
            return Ok(Config::load(|_| None));
        }
        check(result)?;
        if length > 65536 {
            return Err(-3);
        }
        let mut bytes = vec![0; length];
        unsafe {
            check(cc_settings(bytes.as_mut_ptr(), &mut length))?;
        }
        bytes.truncate(length);
        let source = std::str::from_utf8(&bytes).map_err(|_| -3)?;
        Config::from_toml(source).map_err(|_| -3)
    }
    fn draw(
        &mut self,
        frame: &Frame,
        mode: RefreshMode,
        fast: bool,
        ignore: Option<Button>,
    ) -> Result<Option<Button>, i32> {
        let offset = if let Some(offset) = self.offset {
            offset
        } else {
            let result = unsafe { cc_display_init() };
            if result != 0 && result != 8 {
                return Err(result);
            }
            let offset = result as u8;
            self.offset = Some(offset);
            offset
        };
        if let Some(previous) = self.last_refresh {
            let minimum = if mode == RefreshMode::Standard {
                5000
            } else {
                1000
            };
            let remaining = previous + minimum - self.millis();
            if remaining > 0 {
                self.delay(remaining as u32);
            }
        }
        self.last_refresh = Some(self.millis());
        display::refresh(self, frame, mode, fast, offset, ignore)
    }
}
impl DisplayIo for MagTag {
    fn command(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
        unsafe { check(cc_command(command, data.as_ptr(), data.len())) }
    }
    fn reset(&mut self) -> Result<(), i32> {
        unsafe { check(cc_display_reset()) }
    }
    fn busy(&self) -> bool {
        unsafe { cc_busy() != 0 }
    }
    fn buttons(&self) -> u8 {
        unsafe { cc_buttons() as u8 }
    }
    fn millis(&self) -> i64 {
        unsafe { cc_millis() }
    }
    fn delay(&mut self, ms: u32) {
        unsafe { cc_delay(ms) }
    }
    fn begin_capture(&mut self) -> Result<(), i32> {
        unsafe { check(cc_keys_begin()) }
    }
    fn sample_capture(&mut self, capture: &mut display::Capture) {
        loop {
            let mask = unsafe { cc_keys_next() };
            if mask < 0 {
                break;
            }
            capture.sample(mask as u8);
        }
    }
    fn end_capture(&mut self) -> Result<(), i32> {
        unsafe { check(cc_keys_end()) }
    }
}
impl Board for MagTag {
    type Error = i32;
    fn wake_cause(&self) -> WakeCause {
        match unsafe { cc_wake() } {
            0 => WakeCause::ColdBoot,
            1 => WakeCause::Timer,
            2 => WakeCause::Button(Button::Set),
            3 => WakeCause::Button(Button::Reset),
            _ => WakeCause::OtherDeepSleep,
        }
    }
    fn read_persistent(&mut self) -> Result<[u8; STATE_SIZE], i32> {
        let mut bytes = [0; STATE_SIZE];
        unsafe {
            cc_read_state(bytes.as_mut_ptr());
        }
        Ok(bytes)
    }
    fn write_persistent(&mut self, bytes: &[u8; STATE_SIZE]) -> Result<(), i32> {
        unsafe {
            cc_write_state(bytes.as_ptr());
        }
        Ok(())
    }
    fn wall_time(&self) -> i64 {
        unsafe { cc_time() }
    }
    fn sync_clock(&mut self, ssid: &str, password: &str) -> Result<(), i32> {
        let ssid = CString::new(ssid).map_err(|_| -3)?;
        let password = CString::new(password).map_err(|_| -3)?;
        unsafe { check(cc_sync(ssid.as_ptr(), password.as_ptr())) }
    }
    fn battery_voltage(&mut self) -> Option<f64> {
        let mv = unsafe { cc_battery_mv() };
        // CircuitPython analogio quantizes calibrated millivolts to a u16 before
        // code.py converts back using 3.3 * 2 / 65535. Preserve that boundary.
        (mv >= 0).then(|| f64::from(mv.min(6600) * 65535 / 6600) * (6.6 / 65535.))
    }
    fn render(&mut self, request: &RenderRequest, config: &Config) -> Result<Option<Button>, i32> {
        self.draw(
            &Frame::screen(request, config),
            request.mode,
            request.use_fast,
            request.ignore_button_until_release,
        )
    }
    fn startup_status(&mut self, status: StartupStatus, config: &Config) -> Result<(), i32> {
        self.draw(&Frame::status(status), config.refresh_mode, false, None)?;
        Ok(())
    }
    fn wait_for_buttons_released(&mut self, seconds: u32) -> Result<(), i32> {
        let deadline = self.millis() + i64::from(seconds) * 1000;
        while self.buttons() != 0 && self.millis() < deadline {
            self.delay(50);
        }
        Ok(())
    }
    fn sleep(&mut self, seconds: u64) -> Result<(), i32> {
        unsafe { check(cc_sleep(seconds)) }
    }
    // Deliberately no logger: never blocks on a missing USB serial reader.
}
