//! IPC-2221's sums: the track width that carries a current, the current a
//! width carries, and the gap a voltage needs.

/// How much hotter than the air a track may run, in °C.
pub const TEMPERATURE_RISE: f64 = 10.0;

/// The track width, in millimetres, that carries `amps` on an outer layer of
/// `ounces` copper for a [`TEMPERATURE_RISE`] rise (IPC-2221).
pub fn width_for_current(amps: f64, ounces: f64) -> f64 {
    if amps <= 0.0 {
        return 0.0;
    }
    // I = k · ΔT^0.44 · A^0.725, with A in square mils and k for outer layers.
    let k = 0.048;
    let area = (amps / (k * TEMPERATURE_RISE.powf(0.44))).powf(1.0 / 0.725);
    let thickness_mils = 1.378 * ounces.max(0.1);
    area / thickness_mils * 0.0254
}

/// The current, in amps, that warms a track `width` millimetres wide in
/// `ounces` copper by [`TEMPERATURE_RISE`]: half as much on an inner layer
/// as on an `outer` one (IPC-2221).
pub fn current_for_width(width: f64, ounces: f64, outer: bool) -> f64 {
    let k = if outer { 0.048 } else { 0.024 };
    let area = width.max(0.0) / 0.0254 * 1.378 * ounces.max(0.1);
    k * TEMPERATURE_RISE.powf(0.44) * area.powf(0.725)
}

/// The least gap, in millimetres, between uncoated outer-layer conductors
/// `volts` apart (IPC-2221, B4).
pub fn clearance_for_voltage(volts: f64) -> f64 {
    let v = volts.abs();
    match v {
        v if v <= 30.0 => 0.1,
        v if v <= 150.0 => 0.6,
        v if v <= 300.0 => 1.25,
        v if v <= 500.0 => 2.5,
        v => 2.5 + 0.005 * (v - 500.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_follows_the_ipc_chart() {
        // About 0.30 mm for 1 A in 1 oz copper, half that in 2 oz.
        let one = width_for_current(1.0, 1.0);
        assert!((one - 0.30).abs() < 0.01, "{one}");
        assert!((width_for_current(1.0, 2.0) - one / 2.0).abs() < 1e-9);
        assert!(width_for_current(3.0, 1.0) > 1.0);
        assert_eq!(width_for_current(0.0, 1.0), 0.0);
        // And back again.
        assert!((current_for_width(one, 1.0, true) - 1.0).abs() < 1e-9);
        assert!((current_for_width(one, 1.0, false) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn clearance_steps_up_with_voltage() {
        assert_eq!(clearance_for_voltage(3.3), 0.1);
        assert_eq!(clearance_for_voltage(48.0), 0.6);
        assert_eq!(clearance_for_voltage(-240.0), 1.25);
        assert!((clearance_for_voltage(600.0) - 3.0).abs() < 1e-9);
    }
}
