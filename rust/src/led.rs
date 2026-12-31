//! The status LED of the tablet, an AW99703 on the first I2C bus behind the
//! LED_EN GPIO, driven by the C part.  The boot loader blinks the same LED
//! for its recovery heartbeat, and the image uses it the same way: it is the
//! only thing that shows what the image is doing.

use crate::zephyr;

unsafe extern "C" {
	fn ferrari_led_init() -> i32;
	fn ferrari_led_set(on: i32);
}

/// The status LED, or a dark stand-in when it could not be reached.
pub struct Led {
	reached: bool,
}

impl Led {
	/// Bring the LED up.  The image has to come up without it, so a failure
	/// only leaves it dark.
	pub fn new() -> Self {
		Self {
			// SAFETY: plain function without preconditions.
			reached: unsafe { ferrari_led_init() } == 0,
		}
	}

	/// Switch the LED on or off.
	pub fn set(&self, on: bool) {
		if self.reached {
			// SAFETY: plain function without preconditions.
			unsafe { ferrari_led_set(i32::from(on)) };
		}
	}

	/// Light the LED for `on_ms`, then dark for `off_ms`.  The chip ramps
	/// the current over half a second, so pulses shorter than that barely
	/// show.
	pub fn pulse(&self, on_ms: i64, off_ms: i64) {
		self.set(true);
		zephyr::sleep_ms(on_ms);
		self.set(false);
		if off_ms > 0 {
			zephyr::sleep_ms(off_ms);
		}
	}
}
