use coffeeclock_core::{Button, Config, RefreshMode, RenderRequest, Screen, StartupStatus};
use coffeeclock_firmware::display::*;

#[derive(Default)]
struct Bus {
    commands: Vec<(u8, Vec<u8>)>,
    time: i64,
    stuck: bool,
    resets: usize,
    busy_for: i64,
    activated_at: Option<i64>,
}
impl DisplayIo for Bus {
    fn command(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
        if command == 0x20 {
            self.activated_at = Some(self.time);
        }
        self.commands.push((command, data.to_vec()));
        Ok(())
    }
    fn reset(&mut self) -> Result<(), i32> {
        self.resets += 1;
        Ok(())
    }
    fn busy(&self) -> bool {
        self.stuck
            || self
                .activated_at
                .is_some_and(|start| self.time - start < self.busy_for)
    }
    fn buttons(&self) -> u8 {
        match self.time {
            100..=199 => 1,
            400..=499 => 2,
            _ => 0,
        }
    }
    fn millis(&self) -> i64 {
        self.time
    }
    fn delay(&mut self, ms: u32) {
        self.time += i64::from(ms);
    }
}
fn black(frame: &Frame, x: usize, y: usize) -> bool {
    let bit = (295 - x) * 128 + y;
    frame.0[bit / 8] & (0x80 >> (bit % 8)) == 0
}
#[test]
fn rotation_and_clipping_match_circuitpython_270() {
    let mut frame = Frame::default();
    frame.black(0, 0);
    frame.black(295, 127);
    frame.black(-1, 0);
    frame.black(296, 128);
    assert_eq!(frame.0[295 * 16], 0x7f);
    assert_eq!(frame.0[15], 0xfe);
    assert_eq!(frame.0.iter().map(|b| (!b).count_ones()).sum::<u32>(), 2);
}
#[test]
fn footer_arrows_match_python_and_hardware_columns() {
    let frame = Frame::screen(
        &RenderRequest {
            screen: Screen::Idle,
            battery: 0,
            mode: RefreshMode::Fast,
            use_fast: false,
            ignore_button_until_release: None,
        },
        &Config::load(|_| None),
    );
    for x in [24, 243] {
        for y in 117..=122 {
            assert!(black(&frame, x, y));
        }
        for inset in 0..5 {
            assert!(black(&frame, x - 4 + inset, 123 + inset));
            assert!(black(&frame, x + 4 - inset, 123 + inset));
        }
    }
    let status = Frame::status(StartupStatus::WaitingForTime);
    assert!(!black(&status, 24, 117));
    assert!(!black(&status, 243, 127));
}
#[test]
fn exact_full_fast_and_standard_waveforms_and_two_planes() {
    for (mode, fast, offset, update, border) in [
        (RefreshMode::Fast, false, 0, 0xf7, 5),
        (RefreshMode::Fast, true, 8, 0xd7, 0x80),
        (RefreshMode::Mono, true, 0, 0xf7, 5),
        (RefreshMode::Standard, false, 0, 0xc7, 3),
        (RefreshMode::Standard, false, 8, 0xc7, 3),
    ] {
        let mut bus = Bus {
            busy_for: 600,
            ..Bus::default()
        };
        let frame = Frame::default();
        let button = refresh(&mut bus, &frame, mode, fast, offset, None).unwrap();
        assert_eq!(bus.resets, 1);
        assert_eq!(button, Some(Button::Reset)); // latest press during busy period
        assert!(bus.commands.contains(&(0x22, vec![update])));
        assert!(bus.commands.contains(&(0x3c, vec![border])));
        assert_eq!(
            bus.commands
                .iter()
                .filter(|(c, d)| *c == 0x44 && *d == [offset / 8, offset / 8 + 15])
                .count(),
            2
        );
        for plane in [0x24, 0x26] {
            assert!(bus.commands.contains(&(plane, frame.0.to_vec())));
        }
        assert_eq!(bus.commands[bus.commands.len() - 2], (0x20, vec![]));
        assert_eq!(bus.commands.last(), Some(&(0x10, vec![1])));
        if mode == RefreshMode::Standard {
            assert!(bus
                .commands
                .iter()
                .any(|(c, d)| *c == 0x32 && d.len() == 153));
            assert!(bus
                .commands
                .contains(&(0x2c, vec![if offset == 8 { 0x24 } else { 0x28 }])));
        } else {
            assert!(!bus.commands.iter().any(|(c, _)| *c == 0x32));
        }
    }
}
#[test]
fn held_trigger_is_ignored_until_released_and_latest_press_wins() {
    let mut keys = Capture::new(Some(Button::Set));
    keys.sample(1);
    keys.sample(1);
    assert_eq!(keys.latest(), None);
    keys.sample(3);
    assert_eq!(keys.latest(), Some(Button::Reset));
    keys.sample(0);
    keys.sample(1);
    assert_eq!(keys.latest(), Some(Button::Set));
    keys.sample(0);
    keys.sample(3);
    assert_eq!(keys.latest(), Some(Button::Reset));
}
#[test]
fn broken_busy_pin_fails_bounded_without_sleeping_panel_mid_refresh() {
    let mut bus = Bus {
        stuck: true,
        ..Bus::default()
    };
    assert_eq!(
        refresh(
            &mut bus,
            &Frame::default(),
            RefreshMode::Mono,
            false,
            0,
            None
        ),
        Err(-1)
    );
    assert!(bus.time < 31000);
    assert!(!bus.commands.iter().any(|(c, _)| *c == 0x10));
}
#[test]
fn malformed_initialization_is_rejected() {
    for bytes in [&[0x12][..], &[0x12, 0, 2, 1], &[0x12, 0x80, 0]] {
        assert_eq!(sequence(&mut Bus::default(), bytes), Err(-2));
    }
}
#[test]
fn active_brew_is_not_replaced_by_recharge_title() {
    let config = Config::load(|_| None);
    let mut request = RenderRequest {
        screen: Screen::Brewed {
            time: "12:34".into(),
            freshness: "fresh".into(),
        },
        battery: 0,
        mode: RefreshMode::Mono,
        use_fast: false,
        ignore_button_until_release: None,
    };
    let normal = Frame::screen(&request, &config);
    request.battery = 0x80;
    assert_eq!(normal.0, Frame::screen(&request, &config).0);
    request.screen = Screen::Idle;
    let low = Frame::screen(&request, &config);
    request.battery = 0;
    assert_ne!(low.0, Frame::screen(&request, &config).0);
}

#[test]
fn capture_ends_when_busy_clears_not_at_one_second() {
    let mut bus = Bus {
        busy_for: 300,
        ..Bus::default()
    };
    assert_eq!(
        refresh(
            &mut bus,
            &Frame::default(),
            RefreshMode::Mono,
            false,
            0,
            None
        ),
        Ok(Some(Button::Set))
    );
    // Reset at 400 ms is after BUSY and must not become a follow-up action.
    let mut idle = Bus::default();
    assert_eq!(
        refresh(
            &mut idle,
            &Frame::default(),
            RefreshMode::Mono,
            false,
            0,
            None
        ),
        Ok(None)
    );
}

#[test]
fn multiline_labels_match_reference_glyph_bounds() {
    let mut multiline = Frame::default();
    multiline.label("first\nsecond", 1, 148, 64, true);
    let mut expected = Frame::default();
    // Width 36, height 27; Python round(13.5) = 14. Lines share left edge.
    expected.label("first", 1, 130, 56, false);
    expected.label("second", 1, 130, 71, false);
    assert_eq!(multiline.0, expected.0);
    let mut trailing = Frame::default();
    trailing.label("first\n", 1, 148, 64, true);
    let mut single = Frame::default();
    single.label("first", 1, 148, 64, true);
    assert_eq!(trailing.0, single.0); // empty trailing line adds no glyph bounds
    let mut tab = Frame::default();
    tab.label("a\tb", 1, 148, 64, true);
    let mut spaces = Frame::default();
    spaces.label("a    b", 1, 148, 64, true);
    assert_eq!(tab.0, spaces.0); // Display_Text 3.3.4 defaults to four spaces
}

#[test]
fn complete_frames_match_real_python_label_fixtures() {
    let mut config = Config::load(|_| None);
    config.idle_subtitle = "first\nsecond".into();
    for (screen, battery, fixture) in [
        (Screen::Idle, 0, include_bytes!("fixtures/idle.bin")),
        (
            Screen::Brewed {
                time: "22:13".into(),
                freshness: "first\nsecond".into(),
            },
            138,
            include_bytes!("fixtures/brewed.bin"),
        ),
    ] {
        let frame = Frame::screen(
            &RenderRequest {
                screen,
                battery,
                mode: RefreshMode::Fast,
                use_fast: false,
                ignore_button_until_release: None,
            },
            &config,
        );
        assert!(
            frame.0 == *fixture,
            "frame mismatch; battery={battery}; first byte={:?}",
            frame.0.iter().zip(fixture).position(|(a, b)| a != b)
        );
    }
    let mut labels = Frame::default();
    for (text, y) in [
        ("first\nsecond", 25),
        ("first\n", 64),
        ("\nfirst\tsecond", 100),
    ] {
        labels.label(text, 1, 148, y, true);
    }
    assert_eq!(&labels.0, include_bytes!("fixtures/labels.bin"));
}
