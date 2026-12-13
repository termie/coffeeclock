//! Host acceptance tests: the board is fake, but all decisions go through the
//! public core. Scenarios mirror tests/test_coffeeclock.py and device/code.py.
use coffeeclock_core::{
    run, Board, Button, Config, RefreshMode, RenderRequest, RunOutcome, Screen, StartupStatus,
    State, WakeCause, STATE_SIZE,
};
use std::collections::VecDeque;

const NOW: i64 = 1_700_000_000; // 2023-11-14 22:13:20 UTC

fn config(settings: &[(&str, &str)]) -> Config {
    Config::load(|key| {
        settings
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| (*value).into())
            .or_else(|| match key {
                "WIFI_SSID" => Some("test-network".into()),
                "WIFI_PASSWORD" => Some("test-only-password".into()),
                _ => None,
            })
    })
}

struct FakeBoard {
    now: i64,
    wake: WakeCause,
    retained: [u8; STATE_SIZE],
    sync_result: Result<Option<i64>, ()>,
    sync_calls: usize,
    voltage: Option<f64>,
    draws: Vec<RenderRequest>,
    statuses: Vec<StartupStatus>,
    // A refresh can advance wall time and return the latest captured press.
    refresh_results: VecDeque<(i64, Option<Button>)>,
    events: Vec<&'static str>,
    logs: Vec<String>,
    sleep_seconds: Option<u64>,
}

impl Default for FakeBoard {
    fn default() -> Self {
        Self {
            now: NOW,
            wake: WakeCause::ColdBoot,
            retained: [0; STATE_SIZE],
            sync_result: Ok(None),
            sync_calls: 0,
            voltage: Some(4.2),
            draws: vec![],
            statuses: vec![],
            refresh_results: VecDeque::new(),
            events: vec![],
            logs: vec![],
            sleep_seconds: None,
        }
    }
}

impl Board for FakeBoard {
    type Error = ();

    fn wake_cause(&self) -> WakeCause {
        self.wake
    }
    fn read_persistent(&mut self) -> Result<[u8; STATE_SIZE], ()> {
        self.events.push("read");
        Ok(self.retained)
    }
    fn write_persistent(&mut self, bytes: &[u8; STATE_SIZE]) -> Result<(), ()> {
        self.events.push("persist");
        self.retained = *bytes;
        Ok(())
    }
    fn wall_time(&self) -> i64 {
        self.now
    }
    fn sync_clock(&mut self, ssid: &str, password: &str) -> Result<(), ()> {
        assert!(!ssid.is_empty());
        assert!(!password.is_empty());
        self.events.push("sync");
        self.sync_calls += 1;
        if let Some(time) = self.sync_result? {
            self.now = time;
        }
        Ok(())
    }
    fn battery_voltage(&mut self) -> Option<f64> {
        self.events.push("battery");
        self.voltage
    }
    fn render(&mut self, request: &RenderRequest, _: &Config) -> Result<Option<Button>, ()> {
        self.events.push("draw");
        self.draws.push(request.clone());
        let (elapsed, button) = self.refresh_results.pop_front().unwrap_or((0, None));
        self.now += elapsed;
        Ok(button)
    }
    fn startup_status(&mut self, status: StartupStatus, _: &Config) -> Result<(), ()> {
        self.events.push("status");
        self.statuses.push(status);
        Ok(())
    }
    fn wait_for_buttons_released(&mut self, timeout_seconds: u32) -> Result<(), ()> {
        assert_eq!(timeout_seconds, 5);
        self.events.push("release");
        Ok(())
    }
    fn sleep(&mut self, seconds: u64) -> Result<(), ()> {
        self.events.push("sleep");
        self.sleep_seconds = Some(seconds);
        Ok(())
    }
    fn log(&mut self, message: &str) {
        self.logs.push(message.into());
    }
}

impl FakeBoard {
    fn run(&mut self, cfg: &Config) -> State {
        self.events.clear();
        self.sleep_seconds = None;
        let RunOutcome::Sleeping { seconds, state } = run(self, cfg).unwrap() else {
            panic!("expected deep sleep");
        };
        assert_eq!(self.sleep_seconds, Some(seconds));
        assert!(seconds >= 1);
        assert_eq!(
            self.events[self.events.len() - 3..],
            ["persist", "release", "sleep"]
        );
        assert_eq!(State::decode(&self.retained), Some(state.clone()));
        state
    }

    fn wake(&mut self, now: i64, cause: WakeCause, cfg: &Config) -> State {
        self.now = now;
        self.wake = cause;
        self.run(cfg)
    }

    fn last_screen(&self) -> &Screen {
        &self.draws.last().unwrap().screen
    }
}

fn brewed(time: &str, freshness: &str) -> Screen {
    Screen::Brewed {
        time: time.into(),
        freshness: freshness.into(),
    }
}

#[test]
fn configuration_errors_stop_without_network_persistence_or_sleep() {
    for (settings, status) in [
        (vec![("WIFI_SSID", "")], StartupStatus::MissingWifi),
        (vec![("TZ", "Not/A_Zone")], StartupStatus::InvalidTimezone),
    ] {
        let mut board = FakeBoard::default();
        assert_eq!(
            run(&mut board, &config(&settings)),
            Ok(RunOutcome::Stopped(status))
        );
        assert_eq!(board.statuses, [status]);
        assert_eq!(board.events, ["status"]);
        assert_eq!(board.sync_calls, 0);
    }
}

#[test]
fn flat_settings_defaults_validation_and_legacy_credentials() {
    let cfg = Config::from_toml(
        r#"
CIRCUITPY_WIFI_SSID = "legacy-test-network"
CIRCUITPY_WIFI_PASSWORD = "test-only-password"
SYNC_INTERVAL_HOURS = 0
BREW_STEP_MINUTES = "not-an-int"
DISPLAY_REFRESH_MODE = "turbo"
BATTERY_DISPLAY_PERCENT = 101
BATTERY_RECHARGE_PERCENT = -1
"#,
    )
    .unwrap();
    assert_eq!(cfg.ssid, "legacy-test-network");
    assert_eq!(cfg.password, "test-only-password");
    assert_eq!(cfg.sync_interval, 43_200);
    assert_eq!(cfg.brew_step_minutes, 20);
    assert_eq!(
        cfg.stages.iter().map(|s| s.seconds).collect::<Vec<_>>(),
        [0, 1200, 2400, 3600]
    );
    assert_eq!(cfg.reset_seconds, Some(4800));
    assert_eq!(cfg.refresh_mode, RefreshMode::Fast);
    assert_eq!(
        (cfg.battery_display_percent, cfg.battery_recharge_percent),
        (20, 10)
    );
    assert_eq!(
        (&*cfg.idle_title, &*cfg.idle_subtitle, &*cfg.brewed_title),
        ("PLEASE", "press left button when you brew", "BREWED AT")
    );
    let mut board = FakeBoard::default();
    board.run(&cfg);
    assert!(board.logs.iter().any(|s| s.contains("CIRCUITPY_WIFI_SSID")));
    assert!(!board.logs.join("\n").contains("test-only-password"));
    assert!(!board.logs.join("\n").contains("legacy-test-network"));
    let preferred = Config::from_toml(
        "WIFI_SSID='new'\nWIFI_PASSWORD='new-test-password'\nCIRCUITPY_WIFI_SSID='old'",
    )
    .unwrap();
    assert_eq!(preferred.ssid, "new");
    assert_eq!(preferred.password, "new-test-password");
    assert!(preferred.warnings.is_empty());
}

#[test]
fn cold_boot_sync_then_silent_background_sync() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    let state = board.run(&cfg);
    assert_eq!(
        board.events,
        ["sync", "battery", "draw", "persist", "release", "sleep"]
    );
    assert_eq!(board.draws.len(), 1);
    assert_eq!(board.last_screen(), &Screen::Idle);
    assert!(!board.draws[0].use_fast);
    assert_eq!(board.draws[0].battery, 0);
    assert!(board.statuses.is_empty());
    assert_eq!(state.last_sync_at, NOW);
    assert_eq!(state.next_sync_at, NOW + 43_200);
    assert_eq!(board.sleep_seconds, Some(43_201));
    board.wake(NOW + 43_201, WakeCause::Timer, &cfg);
    assert_eq!(board.sync_calls, 2);
    assert_eq!(board.draws.len(), 1);
    assert_eq!(board.sleep_seconds, Some(43_201));
}

#[test]
fn set_restarts_timer_even_when_same_minute_does_not_redraw_then_stages_expire() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW + 5, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(
        board.last_screen(),
        &brewed("22:13", "fresh & hot - peak flavor")
    );
    assert_eq!(board.sleep_seconds, Some(1201));
    assert!(board.draws.last().unwrap().use_fast);
    assert_eq!(
        board.draws.last().unwrap().ignore_button_until_release,
        Some(Button::Set)
    );
    let start = NOW + 15;
    let state = board.wake(start, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(state.brewed_at, start);
    assert_eq!(board.draws.len(), 2);
    for (elapsed, text) in [
        (1200, "still cozy - tasting notes intact"),
        (2400, "getting questionable..."),
        (3600, "bold choice - time for a fresh pot?"),
    ] {
        let draws = board.draws.len();
        board.wake(start + elapsed, WakeCause::Timer, &cfg);
        assert_eq!(board.last_screen(), &brewed("22:13", text));
        assert_eq!(board.draws.len(), draws + 1);
        assert_eq!(board.sleep_seconds, Some(1201));
    }
    let state = board.wake(start + 4800, WakeCause::Timer, &cfg);
    assert!(!state.has_brew);
    assert_eq!(state.brewed_at, 0);
    assert_eq!(board.last_screen(), &Screen::Idle);
    let draws = board.draws.len();
    board.wake(start + 4801, WakeCause::Button(Button::Reset), &cfg);
    assert_eq!(board.draws.len(), draws);
    assert_eq!(board.sync_calls, 1);
}

#[test]
fn rightmost_reset_clears_active_brew() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW + 60, WakeCause::Button(Button::Set), &cfg);
    let state = board.wake(NOW + 61, WakeCause::Button(Button::Reset), &cfg);
    assert!(!state.has_brew);
    assert_eq!(board.last_screen(), &Screen::Idle);
    assert_eq!(
        board.draws.last().unwrap().ignore_button_until_release,
        Some(Button::Reset)
    );
    assert_eq!(board.sync_calls, 1);
}

#[test]
fn custom_stages_sort_stably_stop_at_gap_and_default_expiry_follows_last_stage() {
    let cfg = config(&[
        ("BREW_STAGE_1_MINUTES", "15"),
        ("BREW_STAGE_1_TEXT", "warm"),
        ("BREW_STAGE_2_MINUTES", "0"),
        ("BREW_STAGE_2_TEXT", "first"),
        ("BREW_STAGE_3_MINUTES", "0"),
        ("BREW_STAGE_3_TEXT", "  last equal  "),
        ("BREW_STAGE_5_TEXT", "ignored after gap"),
        ("IDLE_TITLE", " BREW "),
        ("IDLE_SUBTITLE", "tap left"),
        ("BREWED_TITLE", "MADE AT"),
    ]);
    assert_eq!(cfg.stages.len(), 3);
    assert_eq!(cfg.reset_seconds, Some(35 * 60));
    assert_eq!(cfg.idle_title, "BREW");
    assert_eq!(cfg.idle_subtitle, "tap left");
    assert_eq!(cfg.brewed_title, "MADE AT");
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.last_screen(), &brewed("22:13", "  last equal  "));
    assert_eq!(board.sleep_seconds, Some(901));
    board.wake(NOW + 900, WakeCause::Timer, &cfg);
    assert_eq!(board.last_screen(), &brewed("22:13", "warm"));
    assert_eq!(board.sleep_seconds, Some(1201));
    board.wake(NOW + 2100, WakeCause::Timer, &cfg);
    assert_eq!(board.last_screen(), &Screen::Idle);
}

#[test]
fn delayed_first_stage_is_blank_and_zero_reset_disables_expiry() {
    let cfg = config(&[
        ("BREW_STAGE_1_MINUTES", "15"),
        ("BREW_STAGE_1_TEXT", "warm"),
        ("BREW_RESET_MINUTES", "0"),
    ]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.last_screen(), &brewed("22:13", ""));
    assert_eq!(board.sleep_seconds, Some(901));
    board.wake(NOW + 900, WakeCause::Timer, &cfg);
    assert_eq!(board.last_screen(), &brewed("22:13", "warm"));
    assert_eq!(board.sleep_seconds, Some(43_200 - 900 + 1));
    let state = board.wake(NOW + 86_400, WakeCause::Timer, &cfg);
    assert!(state.has_brew);
    assert_eq!(board.last_screen(), &brewed("22:13", "warm"));
}

#[test]
fn identical_stage_text_does_not_redraw_but_persists_latest_stage() {
    let cfg = config(&[("BREW_STAGE_1_TEXT", "same"), ("BREW_STAGE_2_TEXT", "same")]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    let state = board.wake(NOW + 1200, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.len(), 2);
    assert_eq!(state.rendered_stage, 1);
    assert_eq!(board.sleep_seconds, Some(1201));
}

#[test]
fn minute_display_uses_utc_brew_timestamp_and_fixed_offset_across_midnight() {
    let cfg = config(&[("UTC_OFFSET_MINUTES", "120")]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(
        board.last_screen(),
        &brewed("00:13", "fresh & hot - peak flavor")
    );
    let state = board.wake(NOW + 40, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(state.brewed_at, NOW + 40);
    assert_eq!(
        board.last_screen(),
        &brewed("00:14", "fresh & hot - peak flavor")
    );
    assert_eq!(cfg.format_time(-1), "01:59");
}

#[test]
fn iana_timezone_observes_dst_forward_and_repeated_hour() {
    let cfg = config(&[("TZ", "America/New_York"), ("UTC_OFFSET_MINUTES", "999")]);
    // UTC timestamps at either side of the 2024 spring and autumn transitions.
    for (timestamp, expected) in [
        (1_710_053_940, "01:59"),
        (1_710_054_000, "03:00"),
        (1_730_611_740, "01:29"),
        (1_730_615_340, "01:29"),
    ] {
        let mut board = FakeBoard {
            now: timestamp,
            ..FakeBoard::default()
        };
        board.run(&cfg);
        let state = board.wake(timestamp, WakeCause::Button(Button::Set), &cfg);
        assert_eq!(state.brewed_at, timestamp);
        assert_eq!(
            board.last_screen(),
            &brewed(expected, "fresh & hot - peak flavor")
        );
    }
}

#[test]
fn first_draw_full_then_ten_fast_updates_then_full() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    for step in 1..=11 {
        let button = if step % 2 == 1 {
            Button::Set
        } else {
            Button::Reset
        };
        let state = board.wake(NOW + step * 120, WakeCause::Button(button), &cfg);
        assert_eq!(board.draws.last().unwrap().use_fast, step <= 10);
        assert_eq!(
            state.fast_refresh_count,
            if step <= 10 { step as u8 } else { 0 }
        );
    }
}

#[test]
fn mono_and_standard_never_request_fast_refresh() {
    for (setting, mode) in [
        ("mono", RefreshMode::Mono),
        ("standard", RefreshMode::Standard),
    ] {
        let cfg = config(&[("DISPLAY_REFRESH_MODE", setting)]);
        let mut board = FakeBoard::default();
        board.run(&cfg);
        board.wake(NOW + 60, WakeCause::Button(Button::Set), &cfg);
        for draw in board.draws {
            assert_eq!(draw.mode, mode);
            assert!(!draw.use_fast);
        }
    }
}

#[test]
fn battery_bands_deduplicate_and_recharge_does_not_replace_active_brew() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.voltage = Some(3.70);
    board.wake(NOW, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.len(), 1);
    board.voltage = Some(3.60);
    board.wake(NOW, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.last().unwrap().battery, 20);
    board.voltage = Some(3.61);
    board.wake(NOW, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.len(), 2);
    board.voltage = Some(3.54);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.draws.last().unwrap().battery, 0x80 | 10);
    assert!(matches!(board.last_screen(), Screen::Brewed { .. }));
    board.wake(NOW, WakeCause::Button(Button::Reset), &cfg);
    assert_eq!(board.last_screen(), &Screen::Idle);
    assert_eq!(board.draws.last().unwrap().battery, 0x80 | 10);
    board.voltage = Some(4.2);
    board.wake(NOW, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.last().unwrap().battery, 0);
    assert_eq!(board.last_screen(), &Screen::Idle);
}

#[test]
fn battery_thresholds_are_strict_for_footer_and_inclusive_for_recharge() {
    let cfg = config(&[]);
    for (voltage, status) in [(3.69, 0), (3.55, 0x80 | 10), (3.30, 0x80 | 10)] {
        let mut board = FakeBoard {
            voltage: Some(voltage),
            ..FakeBoard::default()
        };
        board.run(&cfg);
        assert_eq!(board.draws[0].battery, status);
    }
    for (cutoff, expected) in [("100", 30 | 0x80), ("0", 0x80)] {
        let cfg = config(&[
            ("BATTERY_DISPLAY_PERCENT", cutoff),
            ("BATTERY_RECHARGE_PERCENT", "30"),
        ]);
        let mut board = FakeBoard {
            voltage: Some(3.72),
            ..FakeBoard::default()
        };
        board.run(&cfg);
        assert_eq!(board.draws[0].battery, expected);
    }
    let mut board = FakeBoard::default();
    board.run(&config(&[("BATTERY_DISPLAY_PERCENT", "100")]));
    assert_eq!(board.draws[0].battery, 100);
}

#[test]
fn unavailable_or_invalid_battery_has_no_warning() {
    for voltage in [None, Some(2.49), Some(4.41), Some(f64::NAN)] {
        let mut board = FakeBoard {
            voltage,
            ..FakeBoard::default()
        };
        board.run(&config(&[]));
        assert_eq!(board.last_screen(), &Screen::Idle);
        assert_eq!(board.draws[0].battery, 0);
    }
}

#[test]
fn refresh_time_reset_is_processed_before_sleep() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.refresh_results.push_back((3, Some(Button::Reset)));
    let state = board.wake(NOW + 60, WakeCause::Button(Button::Set), &cfg);
    assert!(!state.has_brew);
    assert_eq!(board.draws.len(), 3);
    assert_eq!(board.last_screen(), &Screen::Idle);
    assert_eq!(
        board.draws[1].ignore_button_until_release,
        Some(Button::Set)
    );
    assert_eq!(
        board.draws[2].ignore_button_until_release,
        Some(Button::Reset)
    );
    assert_eq!(board.sleep_seconds, Some(43_200 - 63 + 1));
}

#[test]
fn refresh_time_set_uses_post_refresh_clock() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    board.refresh_results.push_back((4, Some(Button::Set)));
    let state = board.wake(NOW + 60, WakeCause::Button(Button::Reset), &cfg);
    assert_eq!(state.brewed_at, NOW + 64);
    assert_eq!(
        board.last_screen(),
        &brewed("22:14", "fresh & hot - peak flavor")
    );
    assert_eq!(board.sleep_seconds, Some(1201));
}

#[test]
fn initial_sync_discards_refresh_follow_up_matching_python_discrepancy() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.refresh_results.push_back((3, Some(Button::Set)));
    let state = board.run(&cfg);
    assert!(!state.has_brew);
    assert_eq!(board.draws.len(), 1);
    assert_eq!(board.sleep_seconds, Some(43_198));
}

#[test]
fn initial_failures_back_off_without_duplicate_status_and_recover_on_set() {
    let cfg = config(&[]);
    let mut board = FakeBoard {
        sync_result: Err(()),
        ..FakeBoard::default()
    };
    for seconds in [60, 120, 300, 600, 900, 900] {
        let state = board.run(&cfg);
        assert!(!state.synced);
        assert_eq!(board.sleep_seconds, Some(seconds));
        assert_eq!(state.next_sync_at, board.now + seconds as i64);
        board.now += seconds as i64;
        board.wake = WakeCause::Timer;
    }
    assert_eq!(board.statuses, [StartupStatus::WaitingForTime]);
    assert!(board.draws.is_empty());
    // Unsynced button wakes retry immediately, rather than waiting for next_sync_at.
    board.now -= 899;
    board.sync_result = Ok(Some(NOW + 10_000));
    board.wake = WakeCause::Button(Button::Set);
    let state = board.run(&cfg);
    assert!(state.synced && state.has_brew);
    assert_eq!(state.brewed_at, NOW + 10_000);
    assert_eq!(state.last_sync_at, NOW + 10_000);
    assert_eq!(state.sync_failures, 0);
    assert!(!board.draws[0].use_fast);
    assert_eq!(
        board.draws[0].ignore_button_until_release,
        Some(Button::Set)
    );
    assert_eq!(board.sleep_seconds, Some(1201));
}

#[test]
fn background_failure_backoff_caps_preserves_brew_and_recovers_silently() {
    let cfg = config(&[("BREW_STAGE_1_TEXT", "fresh"), ("BREW_RESET_MINUTES", "0")]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    board.sync_result = Err(());
    let mut due = NOW + 43_200;
    for (index, seconds) in [900, 1800, 3600, 7200, 7200].into_iter().enumerate() {
        let calls = board.sync_calls;
        let state = board.wake(due - 1, WakeCause::Timer, &cfg);
        assert_eq!(board.sync_calls, calls);
        assert_eq!(state.next_sync_at, due);
        assert_eq!(board.sleep_seconds, Some(2));
        let state = board.wake(due, WakeCause::Timer, &cfg);
        assert_eq!(board.sync_calls, calls + 1);
        assert!(state.synced && state.has_brew);
        assert_eq!(state.brewed_at, NOW);
        assert_eq!(state.last_sync_at, NOW);
        assert_eq!(state.sync_failures, index as u8 + 1);
        assert_eq!(board.sleep_seconds, Some(seconds + 1));
        due += seconds as i64;
    }
    assert_eq!(board.draws.len(), 2);
    board.sync_result = Ok(None);
    let state = board.wake(due, WakeCause::Timer, &cfg);
    assert_eq!(state.sync_failures, 0);
    assert_eq!(state.last_sync_at, due);
    assert_eq!(board.draws.len(), 2);
    assert_eq!(board.sleep_seconds, Some(43_201));
}

#[test]
fn overdue_sync_is_deferred_by_button_and_next_sleep_clamps_to_one_second() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    let state = board.wake(NOW + 43_300, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.sync_calls, 1);
    assert_eq!(state.brewed_at, NOW + 43_300);
    assert_eq!(board.sleep_seconds, Some(1));
    board.wake(NOW + 43_301, WakeCause::Timer, &cfg);
    assert_eq!(board.sync_calls, 2);
}

#[test]
fn background_sync_can_redraw_for_battery_change_or_forward_clock_expiry() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.voltage = Some(3.60);
    board.wake(NOW + 43_200, WakeCause::Timer, &cfg);
    assert_eq!(board.draws.len(), 2);
    assert_eq!(board.draws.last().unwrap().battery, 20);
    board.wake(NOW + 43_200, WakeCause::Button(Button::Set), &cfg);
    board.sync_result = Ok(Some(NOW + 100_000));
    let state = board.wake(NOW + 86_400, WakeCause::Timer, &cfg);
    assert!(!state.has_brew);
    assert_eq!(board.last_screen(), &Screen::Idle);
}

#[test]
fn backward_sync_clamps_elapsed_to_zero_and_preserves_utc_brew_time() {
    let cfg = config(&[("SYNC_INTERVAL_HOURS", "1")]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW + 3500, WakeCause::Button(Button::Set), &cfg);
    board.sync_result = Ok(Some(NOW));
    let state = board.wake(NOW + 3600, WakeCause::Timer, &cfg);
    assert_eq!(state.brewed_at, NOW + 3500);
    assert!(state.has_brew);
    assert_eq!(state.rendered_stage, 0);
    assert_eq!(board.draws.len(), 2);
    assert_eq!(board.sleep_seconds, Some(3601));
}

#[test]
fn rtc_record_matches_python_struct_bytes_and_rejects_bad_headers() {
    // struct.pack('<2sBBBIIIBB', b'CC', 4, 7, 2,
    //             1700000123, 1700000000, 1700043200, 0x37, 20)
    let bytes = [
        0x43, 0x43, 4, 7, 2, 0x7b, 0xf1, 0x53, 0x65, 0, 0xf1, 0x53, 0x65, 0xc0, 0x99, 0x54, 0x65,
        0x37, 20,
    ];
    let state = State {
        synced: true,
        has_brew: true,
        display_valid: true,
        rendered_stage: 2,
        rendered_battery: 20,
        brewed_at: 1_700_000_123,
        last_sync_at: NOW,
        next_sync_at: 1_700_043_200,
        fast_refresh_count: 7,
        sync_failures: 3,
    };
    assert_eq!(state.encode(), bytes);
    assert_eq!(State::decode(&bytes), Some(state));
    assert_eq!(State::decode(&bytes[..18]), None);
    for (index, value) in [(0, 0), (1, 0), (2, 3)] {
        let mut invalid = bytes;
        invalid[index] = value;
        assert_eq!(State::decode(&invalid), None);
    }
}

#[test]
fn deep_sleep_restores_state_hardware_reset_and_corruption_discard_it() {
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    let state = board.wake(NOW + 1, WakeCause::OtherDeepSleep, &cfg);
    assert!(state.has_brew);
    assert_eq!(board.sync_calls, 1);
    assert_eq!(board.draws.len(), 2);
    let state = board.wake(NOW + 2, WakeCause::ColdBoot, &cfg);
    assert!(!state.has_brew);
    assert_eq!(board.sync_calls, 2);
    assert!(!board.draws.last().unwrap().use_fast);
    assert!(!board.events.contains(&"read"));
    board.retained[0] = 0;
    let state = board.wake(NOW + 3, WakeCause::Timer, &cfg);
    assert!(state.synced);
    assert!(!state.has_brew);
    assert_eq!(board.sync_calls, 3);
    assert!(!board.draws.last().unwrap().use_fast);
}

#[test]
fn python_adc_conversion_and_piecewise_battery_curve() {
    use coffeeclock_core::battery::{percent_from_voltage, voltage_from_python_adc};
    // CircuitPython AnalogIn exposes a scaled u16 reading, not the raw 13-bit ADC.
    assert_eq!(voltage_from_python_adc(0), 0.0);
    assert!((voltage_from_python_adc(u16::MAX) - 6.6).abs() < 1e-12);
    for (volts, expected) in [(3.30, 0.0), (3.55, 10.0), (3.62, 15.0), (4.17, 100.0)] {
        assert!((percent_from_voltage(volts).unwrap() - expected).abs() < 1e-10);
    }
    let cfg = config(&[]);
    let mut board = FakeBoard::default();
    for (volts, expected) in [(3.60, 20), (3.54, 0x80 | 10), (4.2, 0)] {
        let adc = (volts * 65535.0 / 6.6_f64).round() as u16;
        board.voltage = Some(voltage_from_python_adc(adc));
        board.run(&cfg);
        assert_eq!(board.draws.last().unwrap().battery, expected);
    }
}

#[test]
fn stage_limit_is_250_and_equal_time_last_stage_wins() {
    let settings: Vec<_> = (1..=251)
        .flat_map(|index| {
            [
                (format!("BREW_STAGE_{index}_TEXT"), format!("stage {index}")),
                (format!("BREW_STAGE_{index}_MINUTES"), "0".into()),
            ]
        })
        .collect();
    let cfg = Config::load(|key| {
        settings
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .or_else(|| match key {
                "WIFI_SSID" | "WIFI_PASSWORD" => Some("test-only".into()),
                _ => None,
            })
    });
    assert_eq!(cfg.stages.len(), 250);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    let state = board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.last_screen(), &brewed("22:13", "stage 250"));
    assert_eq!(state.rendered_stage, 249);
}

#[test]
fn expiry_before_next_stage_is_the_earliest_wake() {
    let cfg = config(&[("BREW_RESET_MINUTES", "5")]);
    let mut board = FakeBoard::default();
    board.run(&cfg);
    board.wake(NOW, WakeCause::Button(Button::Set), &cfg);
    assert_eq!(board.sleep_seconds, Some(301));
    let state = board.wake(NOW + 300, WakeCause::Timer, &cfg);
    assert!(!state.has_brew);
    assert_eq!(board.last_screen(), &Screen::Idle);
}

#[test]
fn failure_counter_saturates_at_persistable_nibble() {
    let cfg = config(&[]);
    let mut board = FakeBoard {
        sync_result: Err(()),
        ..FakeBoard::default()
    };
    for attempt in 1..=20 {
        let state = board.run(&cfg);
        assert_eq!(state.sync_failures, attempt.min(15));
        if attempt >= 5 {
            assert_eq!(board.sleep_seconds, Some(900));
        }
        board.wake = WakeCause::Timer;
        board.now += board.sleep_seconds.unwrap() as i64;
    }
    assert_eq!(board.statuses, [StartupStatus::WaitingForTime]);
}

#[test]
fn rtc_encoding_masks_counters_clamps_negative_and_wraps_unsigned_timestamps() {
    let state = State {
        brewed_at: -1,
        last_sync_at: i64::from(u32::MAX) + 2,
        next_sync_at: i64::from(u32::MAX),
        fast_refresh_count: 0x27,
        sync_failures: 0x33,
        ..State::default()
    };
    let restored = State::decode(&state.encode()).unwrap();
    assert_eq!(restored.brewed_at, 0);
    assert_eq!(restored.last_sync_at, 1);
    assert_eq!(restored.next_sync_at, i64::from(u32::MAX));
    assert_eq!(restored.fast_refresh_count, 7);
    assert_eq!(restored.sync_failures, 3);
}

#[test]
fn differential_lifecycle_matches_executable_python_reference() {
    // cargo runs inside devenv, so its Python child uses the same environment.
    let output = std::process::Command::new("python")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/python_trace.py"
        ))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .expect("Python oracle must be available (run via devenv shell)");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let mut board = FakeBoard::default();
    let mut scenario = "";
    let mut cfg = config(&[]);
    for row in std::str::from_utf8(&output.stdout).unwrap().lines() {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 11, "{row}");
        if fields[0] != scenario {
            scenario = fields[0];
            board = FakeBoard::default();
            cfg = if scenario == "custom" {
                config(&[
                    ("UTC_OFFSET_MINUTES", "0"),
                    ("BREW_STAGE_1_MINUTES", "15"),
                    ("BREW_STAGE_1_TEXT", "warm"),
                    ("BREW_STAGE_2_MINUTES", "15"),
                    ("BREW_STAGE_2_TEXT", "later tie"),
                    ("BREW_RESET_MINUTES", "0"),
                ])
            } else {
                config(&[("UTC_OFFSET_MINUTES", "0")])
            };
        }
        board.now = fields[1].parse().unwrap();
        board.wake = match fields[2] {
            "cold" => WakeCause::ColdBoot,
            "timer" => WakeCause::Timer,
            "set" => WakeCause::Button(Button::Set),
            "reset" => WakeCause::Button(Button::Reset),
            _ => panic!("unknown wake"),
        };
        board.sync_result = if fields[3] == "1" { Err(()) } else { Ok(None) };
        board.voltage = Some(fields[4].parse().unwrap());
        if fields[5] == "1" {
            board.refresh_results.push_back((0, Some(Button::Reset)));
        }
        let first_draw = board.draws.len();
        board.run(&cfg);
        assert_eq!(hex(&board.retained), fields[6], "RTC: {row}");
        assert_eq!(
            board.sleep_seconds.unwrap().to_string(),
            fields[7],
            "sleep: {row}"
        );
        assert_eq!(board.sync_calls.to_string(), fields[8], "radio: {row}");
        assert_eq!(
            (board.draws.len() + board.statuses.len()).to_string(),
            fields[9],
            "refreshes: {row}"
        );
        let draws = board.draws[first_draw..]
            .iter()
            .map(|request| {
                let signature = match &request.screen {
                    Screen::Idle => "idle".to_owned(),
                    Screen::Brewed { time, freshness } => format!("brew|{time}|{freshness}"),
                };
                format!(
                    "{}:{}:{}",
                    request.battery,
                    u8::from(request.use_fast),
                    hex(signature.as_bytes())
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(draws, fields[10], "screens: {row}");
    }
}
