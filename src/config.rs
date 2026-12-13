use chrono::{DateTime, Timelike};
use chrono_tz::Tz;

pub const DEFAULT_STAGE_TEXTS: [&str; 4] = [
    "fresh & hot - peak flavor",
    "still cozy - tasting notes intact",
    "getting questionable...",
    "bold choice - time for a fresh pot?",
];
pub const INIT_RETRY_BACKOFF: [i64; 5] = [60, 120, 300, 600, 900];
pub const BG_RETRY_BACKOFF: [i64; 4] = [900, 1800, 3600, 7200];
pub const MAX_BREW_STAGES: usize = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshMode {
    Fast,
    Mono,
    Standard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub seconds: i64,
    pub text: String,
}

// Deliberately no Debug: credentials must not appear in diagnostic output.
#[derive(Clone)]
pub struct Config {
    pub ssid: String,
    pub password: String,
    pub zone: Option<Tz>,
    pub zone_error: bool,
    pub offset_seconds: i64,
    pub sync_interval: i64,
    pub brew_step_minutes: i64,
    pub stages: Vec<Stage>,
    pub reset_seconds: Option<i64>,
    pub idle_title: String,
    pub idle_subtitle: String,
    pub brewed_title: String,
    pub refresh_mode: RefreshMode,
    pub battery_display_percent: u8,
    pub battery_recharge_percent: u8,
    pub warnings: Vec<String>,
}

impl Config {
    /// Flat CircuitPython settings, supplied by a file parser or board storage.
    /// Invalid numeric values use defaults; stage TEXT is intentionally not trimmed.
    pub fn load(mut get: impl FnMut(&str) -> Option<String>) -> Self {
        let mut warnings = Vec::new();
        let ssid = get("WIFI_SSID").filter(|s| !s.is_empty());
        let (ssid, password) = if let Some(ssid) = ssid {
            (ssid, get("WIFI_PASSWORD").unwrap_or_default())
        } else {
            let ssid = get("CIRCUITPY_WIFI_SSID").unwrap_or_default();
            if !ssid.is_empty() {
                warnings.push("Rename CIRCUITPY_WIFI_SSID/PASSWORD to WIFI_SSID/PASSWORD to prevent automatic Wi-Fi on wake".into());
            }
            (ssid, get("CIRCUITPY_WIFI_PASSWORD").unwrap_or_default())
        };
        let zone_name = text(get("TZ"), "");
        let zone = zone_name.parse::<Tz>().ok();
        let zone_error = !zone_name.is_empty() && zone.is_none();
        let offset_seconds = if zone.is_some() {
            0
        } else {
            integer(
                &mut get,
                &mut warnings,
                "UTC_OFFSET_MINUTES",
                0,
                i64::MIN / 60,
                i64::MAX / 60,
            ) * 60
        };
        let sync_interval = integer(
            &mut get,
            &mut warnings,
            "SYNC_INTERVAL_HOURS",
            12,
            1,
            i64::MAX / 3600,
        ) * 3600;
        let brew_step_minutes = integer(
            &mut get,
            &mut warnings,
            "BREW_STEP_MINUTES",
            20,
            1,
            i64::MAX / (60 * MAX_BREW_STAGES as i64),
        );
        let mut stages = Vec::new();
        for index in 1..=MAX_BREW_STAGES {
            let Some(text) = get(&format!("BREW_STAGE_{index}_TEXT")) else {
                break;
            };
            let minutes = integer(
                &mut get,
                &mut warnings,
                &format!("BREW_STAGE_{index}_MINUTES"),
                (index as i64 - 1) * brew_step_minutes,
                0,
                i64::MAX / 60 - brew_step_minutes,
            );
            stages.push(Stage {
                seconds: minutes * 60,
                text,
            });
        }
        if stages.is_empty() {
            stages = DEFAULT_STAGE_TEXTS
                .iter()
                .enumerate()
                .map(|(i, text)| Stage {
                    seconds: i as i64 * brew_step_minutes * 60,
                    text: (*text).into(),
                })
                .collect();
        }
        stages.sort_by_key(|stage| stage.seconds);
        let default_reset = stages.last().map_or(0, |s| s.seconds / 60) + brew_step_minutes;
        let reset = integer(
            &mut get,
            &mut warnings,
            "BREW_RESET_MINUTES",
            default_reset,
            0,
            i64::MAX / 60,
        );
        let refresh_mode = match text(get("DISPLAY_REFRESH_MODE"), "fast")
            .to_lowercase()
            .as_str()
        {
            "fast" => RefreshMode::Fast,
            "mono" => RefreshMode::Mono,
            "standard" => RefreshMode::Standard,
            _ => {
                warnings.push("Unknown DISPLAY_REFRESH_MODE; using fast".into());
                RefreshMode::Fast
            }
        };
        Self {
            ssid,
            password,
            zone,
            zone_error,
            offset_seconds,
            sync_interval,
            brew_step_minutes,
            stages,
            reset_seconds: (reset != 0).then_some(reset * 60),
            idle_title: text(get("IDLE_TITLE"), "PLEASE"),
            idle_subtitle: text(get("IDLE_SUBTITLE"), "press left button when you brew"),
            brewed_title: text(get("BREWED_TITLE"), "BREWED AT"),
            refresh_mode,
            battery_display_percent: integer(
                &mut get,
                &mut warnings,
                "BATTERY_DISPLAY_PERCENT",
                20,
                0,
                100,
            ) as u8,
            battery_recharge_percent: integer(
                &mut get,
                &mut warnings,
                "BATTERY_RECHARGE_PERCENT",
                10,
                0,
                100,
            ) as u8,
            warnings,
        }
    }

    /// Accepts strings and integers, matching the flat settings.example.toml format.
    pub fn from_toml(source: &str) -> Result<Self, toml::de::Error> {
        let table: toml::Table = toml::from_str(source)?;
        Ok(Self::load(|key| {
            table.get(key).map(|v| match v {
                toml::Value::String(s) => s.clone(),
                toml::Value::Integer(n) => n.to_string(),
                toml::Value::Float(n) => n.to_string(),
                toml::Value::Boolean(b) => b.to_string(),
                _ => format!("{v:?}"),
            })
        }))
    }

    pub fn format_time(&self, timestamp: i64) -> String {
        if let Some(zone) = self.zone {
            if let Some(utc) = DateTime::from_timestamp(timestamp, 0) {
                let local = utc.with_timezone(&zone);
                return format!("{:02}:{:02}", local.hour(), local.minute());
            }
        }
        let seconds = timestamp
            .saturating_add(self.offset_seconds)
            .rem_euclid(86400);
        format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
    }
}

fn text(raw: Option<String>, default: &str) -> String {
    raw.map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.into())
}

fn integer(
    get: &mut impl FnMut(&str) -> Option<String>,
    warnings: &mut Vec<String>,
    key: &str,
    default: i64,
    min: i64,
    max: i64,
) -> i64 {
    let Some(raw) = get(key).filter(|s| !s.is_empty()) else {
        return default;
    };
    match raw.trim().parse::<i64>() {
        Ok(n) if (min..=max).contains(&n) => n,
        _ => {
            warnings.push(format!("Invalid integer for {key}; using {default}"));
            default
        }
    }
}
