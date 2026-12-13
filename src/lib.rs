//! Coffeeclock's Python behavior, independent of GPIO, display and networking.
//! `run` executes one wake through deep sleep (or a configuration-error stop).

pub mod battery;
pub mod board;
pub mod config;
pub mod state;

pub use battery::{battery_status, BATTERY_RECHARGE_FLAG};
pub use board::{Board, Button, RenderRequest, Screen, StartupStatus, WakeCause};
pub use config::{Config, RefreshMode, Stage, BG_RETRY_BACKOFF, INIT_RETRY_BACKOFF};
pub use state::{State, FULL_REFRESH_EVERY, STAGE_BLANK, STAGE_NONE, STATE_SIZE};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Stopped(StartupStatus),
    Sleeping { seconds: u64, state: State },
}

/// None means expired; STAGE_BLANK means no stage has started yet.
pub fn brew_stage_for(
    brewed_at: i64,
    now: i64,
    stages: &[Stage],
    reset_seconds: Option<i64>,
) -> Option<u8> {
    let elapsed = now.saturating_sub(brewed_at).max(0);
    if reset_seconds.is_some_and(|reset| elapsed >= reset) {
        return None;
    }
    let mut active = STAGE_BLANK;
    for (index, stage) in stages.iter().take(config::MAX_BREW_STAGES).enumerate() {
        if elapsed < stage.seconds {
            break;
        }
        active = index as u8;
    }
    Some(active)
}

pub fn next_brew_wake_at(
    brewed_at: i64,
    now: i64,
    stages: &[Stage],
    reset_seconds: Option<i64>,
) -> Option<i64> {
    let elapsed = now.saturating_sub(brewed_at).max(0);
    let stage = stages
        .iter()
        .find(|stage| stage.seconds > elapsed)
        .map(|stage| stage.seconds);
    let reset = reset_seconds.filter(|reset| *reset > elapsed);
    match (stage, reset) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
    .map(|seconds| brewed_at.saturating_add(seconds))
}

pub fn stage_text_for(stage: u8, stages: &[Stage]) -> &str {
    stages
        .get(usize::from(stage))
        .map_or("", |stage| stage.text.as_str())
}

pub fn screen_signature(has_brew: bool, brewed_at: i64, stage: u8, config: &Config) -> Screen {
    if has_brew {
        Screen::Brewed {
            time: config.format_time(brewed_at),
            freshness: stage_text_for(stage, &config.stages).into(),
        }
    } else {
        Screen::Idle
    }
}

pub fn backoff_seconds(table: &[i64], failures: u8) -> i64 {
    table
        .get(usize::from(failures))
        .or_else(|| table.last())
        .copied()
        .unwrap_or(1)
}

fn target(state: &mut State, now: i64, config: &Config) -> (bool, i64, u8) {
    if state.has_brew {
        if let Some(stage) =
            brew_stage_for(state.brewed_at, now, &config.stages, config.reset_seconds)
        {
            return (true, state.brewed_at, stage);
        }
        state.has_brew = false;
        state.brewed_at = 0;
    }
    (false, 0, STAGE_NONE)
}

fn next_wake_at(state: &State, now: i64, config: &Config) -> i64 {
    let mut next = state.next_sync_at;
    if state.has_brew {
        if let Some(brew) =
            next_brew_wake_at(state.brewed_at, now, &config.stages, config.reset_seconds)
        {
            next = next.min(brew);
        }
    }
    next
}

fn sleep_seconds(next: i64, now: i64) -> u64 {
    next.saturating_sub(now).saturating_add(1).max(1) as u64
}

fn sleep<B: Board>(board: &mut B, state: State, seconds: u64) -> Result<RunOutcome, B::Error> {
    board.write_persistent(&state.encode())?;
    board.wait_for_buttons_released(5)?;
    let seconds = seconds.max(1);
    board.sleep(seconds)?;
    Ok(RunOutcome::Sleeping { seconds, state })
}

fn sync_success(state: &mut State, now: i64, config: &Config) {
    state.synced = true;
    state.last_sync_at = now;
    state.next_sync_at = now.saturating_add(config.sync_interval);
    state.sync_failures = 0;
}

pub fn run<B: Board>(board: &mut B, config: &Config) -> Result<RunOutcome, B::Error> {
    for warning in &config.warnings {
        board.log(warning);
    }
    let stop = if config.ssid.is_empty() {
        Some(StartupStatus::MissingWifi)
    } else if config.zone_error {
        Some(StartupStatus::InvalidTimezone)
    } else {
        None
    };
    if let Some(status) = stop {
        board.startup_status(status, config)?;
        return Ok(RunOutcome::Stopped(status));
    }
    let wake = board.wake_cause();
    let mut state = if wake == WakeCause::ColdBoot {
        State::default()
    } else {
        State::decode(&board.read_persistent()?).unwrap_or_default()
    };
    let mut now = board.wall_time();
    let mut previous = screen_signature(
        state.has_brew,
        state.brewed_at,
        state.rendered_stage,
        config,
    );

    if !state.synced {
        if board.sync_clock(&config.ssid, &config.password).is_ok() {
            now = board.wall_time();
            sync_success(&mut state, now, config);
            let ignore = if wake == WakeCause::Button(Button::Set) {
                state.has_brew = true;
                state.brewed_at = now;
                Some(Button::Set)
            } else {
                state.has_brew = false;
                state.brewed_at = 0;
                None
            };
            let (has_brew, brewed_at, stage) = target(&mut state, now, config);
            let battery = battery_status(board.battery_voltage(), config);
            // Match Python's discrepancy: drop the follow-up press on initial successful sync.
            let _ = board.render(
                &RenderRequest {
                    screen: screen_signature(has_brew, brewed_at, stage, config),
                    battery,
                    mode: config.refresh_mode,
                    use_fast: false,
                    ignore_button_until_release: ignore,
                },
                config,
            )?;
            state.display_valid = true;
            state.rendered_stage = stage;
            state.rendered_battery = battery;
            state.fast_refresh_count = 0;
            // Python computes the next brew milestone using pre-render time here.
            let next = next_wake_at(&state, now, config);
            let seconds = sleep_seconds(next, board.wall_time());
            return sleep(board, state, seconds);
        }
        if state.sync_failures == 0 && !state.display_valid {
            board.startup_status(StartupStatus::WaitingForTime, config)?;
        }
        let backoff = backoff_seconds(&INIT_RETRY_BACKOFF, state.sync_failures);
        state.sync_failures = state.sync_failures.saturating_add(1).min(15);
        state.next_sync_at = now.saturating_add(backoff);
        return sleep(board, state, backoff as u64);
    }

    let mut pending = match wake {
        WakeCause::Button(button) => Some(button),
        _ => None,
    };
    // A pin wake takes precedence even when a background sync is overdue.
    if pending.is_none() && now >= state.next_sync_at {
        if board.sync_clock(&config.ssid, &config.password).is_ok() {
            now = board.wall_time();
            sync_success(&mut state, now, config);
        } else {
            let backoff = backoff_seconds(&BG_RETRY_BACKOFF, state.sync_failures);
            state.sync_failures = state.sync_failures.saturating_add(1).min(15);
            state.next_sync_at = now.saturating_add(backoff);
        }
    }

    let battery = battery_status(board.battery_voltage(), config);
    loop {
        let ignore = pending;
        match pending.take() {
            Some(Button::Set) => {
                state.has_brew = true;
                state.brewed_at = now;
            }
            Some(Button::Reset) => {
                state.has_brew = false;
                state.brewed_at = 0;
            }
            None => {}
        }
        let (has_brew, brewed_at, stage) = target(&mut state, now, config);
        let screen = screen_signature(has_brew, brewed_at, stage, config);
        let needs_draw =
            !state.display_valid || battery != state.rendered_battery || screen != previous;
        if needs_draw {
            let use_fast = config.refresh_mode == RefreshMode::Fast
                && state.display_valid
                && state.fast_refresh_count < FULL_REFRESH_EVERY;
            let follow_up = board.render(
                &RenderRequest {
                    screen: screen.clone(),
                    battery,
                    mode: config.refresh_mode,
                    use_fast,
                    ignore_button_until_release: ignore,
                },
                config,
            )?;
            state.display_valid = true;
            state.rendered_stage = stage;
            state.rendered_battery = battery;
            state.fast_refresh_count = if use_fast {
                state.fast_refresh_count + 1
            } else {
                0
            };
            previous = screen;
            if let Some(button) = follow_up {
                pending = Some(button);
                now = board.wall_time();
                continue;
            }
        } else {
            state.rendered_stage = stage;
        }
        break;
    }
    now = board.wall_time();
    let seconds = sleep_seconds(next_wake_at(&state, now, config), now);
    sleep(board, state, seconds)
}
