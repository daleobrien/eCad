//! The web version's `hypot`, in place of the one its `std` comes with. That
//! one rounds perfectly, with multiply-adds a browser has to do in software,
//! and took three quarters of the time a drag did: nearly all our geometry
//! measures distances. This one may be out in the last digit, as a system's
//! may be.

/// What `f64::hypot` calls. `std`'s own gives way to it when they're linked.
#[cfg(target_family = "wasm")]
#[unsafe(no_mangle)]
extern "C" fn hypot(x: f64, y: f64) -> f64 {
    length(x, y)
}

/// The length of (`x`, `y`).
fn length(x: f64, y: f64) -> f64 {
    let squared = x * x + y * y;
    if (1e-280..1e300).contains(&squared) {
        return squared.sqrt();
    }
    // Nought, or so large or small that its square doesn't fit.
    let (x, y) = (x.abs(), y.abs());
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let (long, short) = (x.max(y), x.min(y));
    if long == 0.0 {
        return 0.0;
    }
    let slope = short / long;
    long * (1.0 + slope * slope).sqrt()
}

#[cfg(test)]
mod tests {
    use super::length;

    #[test]
    fn agrees_with_the_systems() {
        let sizes = [
            0.0, 5e-324, 1e-200, 1e-150, 1e-9, 0.1, 0.3, 1.0, 3.0, 4.0, 254.7, 1e9, 1e150, 1e200,
        ];
        for x in sizes {
            for y in sizes {
                for (x, y) in [(x, y), (-x, y), (x, -y)] {
                    let (ours, system) = (length(x, y), x.hypot(y));
                    assert!(
                        (ours - system).abs() <= system * 1e-15,
                        "{x} {y}: {ours} {system}"
                    );
                }
            }
        }
    }

    #[test]
    fn keeps_infinity_and_not_a_number() {
        assert_eq!(length(f64::NAN, f64::NEG_INFINITY), f64::INFINITY);
        assert!(length(f64::NAN, 1.0).is_nan());
    }
}
