use crate::Config;

pub const BATTERY_RECHARGE_FLAG: u8 = 0x80;
pub const BATTERY_VOLTAGES: [f64; 11] = [
    3.30, 3.55, 3.69, 3.75, 3.79, 3.82, 3.87, 3.95, 4.02, 4.10, 4.17,
];

/// Reference CircuitPython ADC conversion. A native adapter should supply calibrated
/// cell voltage instead; this preserves the Python formula for differential tests.
pub fn voltage_from_python_adc(value: u16) -> f64 {
    f64::from(value) * (3.3 * 2.0 / 65535.0)
}

pub fn percent_from_voltage(volts: f64) -> Option<f64> {
    if !(2.5..=4.4).contains(&volts) {
        return None;
    }
    if volts <= BATTERY_VOLTAGES[0] {
        return Some(0.0);
    }
    for index in 1..BATTERY_VOLTAGES.len() {
        let upper = BATTERY_VOLTAGES[index];
        if volts <= upper {
            let lower = BATTERY_VOLTAGES[index - 1];
            return Some(10.0 * (index as f64 - 1.0 + (volts - lower) / (upper - lower)));
        }
    }
    Some(100.0)
}

/// Encodes only screen-visible bands, not the fluctuating raw measurement.
pub fn battery_status(volts: Option<f64>, config: &Config) -> u8 {
    let Some(percent) = volts.and_then(percent_from_voltage) else {
        return 0;
    };
    let cutoff = config.battery_display_percent;
    let band = if percent < f64::from(cutoff) || cutoff == 100 {
        cutoff.min((percent / 10.0).ceil().max(1.0) as u8 * 10)
    } else {
        0
    };
    band | if percent <= f64::from(config.battery_recharge_percent) {
        BATTERY_RECHARGE_FLAG
    } else {
        0
    }
}
