//! The few things done with real numbers that the drawing needs.  The
//! image has no library of mathematics, and the Rust core hands its
//! float functions only to targets that have atomics, which the tablet
//! does not: so they are here, and the host tests try the very same
//! ones.

/// The square root, to the last bit for everything the drawing asks of
/// it: Newton's way from a guess of half the exponent.
pub fn sqrt(x: f32) -> f32 {
	if x.is_nan() || x <= 0.0 {
		return 0.0;
	}
	let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);

	for _ in 0..5 {
		y = 0.5 * (y + x / y);
	}
	y
}

/// The whole number below `x`.
pub fn floor(x: f32) -> f32 {
	let below = x as i64 as f32;

	if below > x { below - 1.0 } else { below }
}

/// The whole number above `x`.
pub fn ceil(x: f32) -> f32 {
	-floor(-x)
}

/// The nearest whole number; a half goes up.
pub fn round(x: f32) -> f32 {
	floor(x + 0.5)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn roots_are_roots() {
		for x in [0.0, 0.25, 2.0, 9.0, 84.0 * 84.0 + 0.5, 1e6, 1e-6, 12345.678] {
			let root = sqrt(x);
			assert!((root * root - x).abs() <= x * 1e-6, "{x}: {root}");
		}
		assert_eq!(sqrt(-1.0), 0.0);
	}

	#[test]
	fn wholes_are_wholes() {
		assert_eq!(floor(2.9), 2.0);
		assert_eq!(floor(-2.0), -2.0);
		assert_eq!(floor(-2.1), -3.0);
		assert_eq!(ceil(2.1), 3.0);
		assert_eq!(ceil(-2.0), -2.0);
		assert_eq!(ceil(-2.9), -2.0);
		assert_eq!(round(2.5), 3.0);
		assert_eq!(round(2.49), 2.0);
		assert_eq!(round(-0.5), 0.0);
	}
}
