//! Reaction to the power button.  Pure logic, so it is tested on the host.

/// Poll period of the power button, in milliseconds.
pub const POLL_MS: i64 = 20;
/// How long the button must be held to send the tablet back to the stock
/// firmware, in milliseconds.
pub const FALLBACK_HOLD_MS: i64 = 3_000;
/// How long after boot the fallback gesture is accepted, in milliseconds.
/// Nothing on the tablet shows when the image starts, so the window also has
/// to cover the boot loader that runs before it.
pub const FALLBACK_WINDOW_MS: i64 = 30_000;
/// How long the button must be held to switch the tablet off, in milliseconds.
pub const POWEROFF_HOLD_MS: i64 = 1_000;

/// What the user asked for by holding the button.
#[derive(Debug, PartialEq, Eq)]
pub enum Gesture {
	/// Send the tablet back to the stock firmware on the next boot.
	FallbackToStock,
	/// Switch the tablet off.
	PowerOff,
}

/// How long the button has been held continuously.
pub struct Hold {
	since: Option<i64>,
}

impl Hold {
	pub fn new() -> Self {
		Self { since: None }
	}

	/// When the current hold began, if the button is held.
	pub fn started_at(&self) -> Option<i64> {
		self.since
	}

	pub fn reset(&mut self) {
		self.since = None;
	}

	/// Takes the button state at time `now` and returns how long the button
	/// has been held, in milliseconds.
	pub fn held_ms(&mut self, now: i64, pressed: bool) -> i64 {
		if !pressed {
			self.since = None;
			return 0;
		}

		now.saturating_sub(*self.since.get_or_insert(now))
	}
}

/// Watches the button from the moment the image starts.
pub struct Guard {
	boot: i64,
	hold: Hold,
}

impl Guard {
	/// `boot` is the time, in milliseconds, the image started at.
	pub fn new(boot: i64) -> Self {
		Self {
			boot,
			hold: Hold::new(),
		}
	}

	/// The gesture completed at time `now`, if any.
	pub fn poll(&mut self, now: i64, pressed: bool) -> Option<Gesture> {
		let since_boot = now.saturating_sub(self.boot);
		let in_window = since_boot < FALLBACK_WINDOW_MS;

		// A hold that began in the other phase does not carry over.
		if self.hold.started_at().is_some_and(|since| {
			(since.saturating_sub(self.boot) < FALLBACK_WINDOW_MS) != in_window
		}) {
			self.hold.reset();
		}

		let held_ms = self.hold.held_ms(now, pressed);

		if in_window {
			(held_ms >= FALLBACK_HOLD_MS).then_some(Gesture::FallbackToStock)
		} else {
			(held_ms >= POWEROFF_HOLD_MS).then_some(Gesture::PowerOff)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The image starts this late, as reported by the kernel clock.
	const BOOT: i64 = 5_000;

	/// Polls `from..=to` with the button held or released and returns the
	/// first gesture together with the time it was reported at.
	fn first_gesture(
		guard: &mut Guard,
		from: i64,
		to: i64,
		pressed: bool,
	) -> Option<(i64, Gesture)> {
		(from..=to)
			.step_by(POLL_MS as usize)
			.filter_map(|now| guard.poll(now, pressed).map(|gesture| (now, gesture)))
			.next()
	}

	#[test]
	fn hold_begins_at_the_first_pressed_poll() {
		let mut hold = Hold::new();

		assert_eq!(hold.started_at(), None);
		assert_eq!(hold.held_ms(BOOT + 10, true), 0);
		assert_eq!(hold.started_at(), Some(BOOT + 10));
		assert_eq!(hold.held_ms(BOOT + 30, true), 20);

		hold.reset();

		assert_eq!(hold.started_at(), None);
	}

	#[test]
	fn idle_reports_nothing() {
		let mut guard = Guard::new(BOOT);

		assert_eq!(first_gesture(&mut guard, BOOT, BOOT + 60_000, false), None);
	}

	#[test]
	fn button_held_since_power_on_falls_back_to_stock() {
		let mut guard = Guard::new(BOOT);

		assert_eq!(
			first_gesture(&mut guard, BOOT, BOOT + 10_000, true),
			Some((BOOT + 3_000, Gesture::FallbackToStock))
		);
	}

	#[test]
	fn long_hold_in_the_window_falls_back_to_stock() {
		let mut guard = Guard::new(BOOT);

		assert_eq!(first_gesture(&mut guard, BOOT, BOOT + 1_000, false), None);
		assert_eq!(
			first_gesture(&mut guard, BOOT + 1_000, BOOT + 10_000, true),
			Some((BOOT + 4_000, Gesture::FallbackToStock))
		);
	}

	#[test]
	fn short_press_in_the_window_does_nothing() {
		let mut guard = Guard::new(BOOT);

		assert_eq!(first_gesture(&mut guard, BOOT, BOOT + 2_000, true), None);
		assert_eq!(
			first_gesture(&mut guard, BOOT + 2_000, BOOT + 10_000, false),
			None
		);
	}

	#[test]
	fn hold_must_be_continuous() {
		let mut guard = Guard::new(BOOT);

		assert_eq!(first_gesture(&mut guard, BOOT, BOOT + 2_900, true), None);
		assert_eq!(
			first_gesture(&mut guard, BOOT + 2_900, BOOT + 2_920, false),
			None
		);
		assert_eq!(
			first_gesture(&mut guard, BOOT + 2_920, BOOT + 5_000, true),
			None
		);
		assert_eq!(
			first_gesture(&mut guard, BOOT + 5_000, BOOT + 10_000, false),
			None
		);
	}

	#[test]
	fn hold_across_the_window_end_starts_over() {
		let mut guard = Guard::new(BOOT);
		let end = BOOT + FALLBACK_WINDOW_MS;

		assert_eq!(first_gesture(&mut guard, end - 500, end - 20, true), None);
		// The hold restarts at the first poll outside the window.
		assert_eq!(
			first_gesture(&mut guard, end, end + 60_000, true),
			Some((end + 1_000, Gesture::PowerOff))
		);
	}

	#[test]
	fn later_hold_only_powers_off() {
		let mut guard = Guard::new(BOOT);
		let later = BOOT + FALLBACK_WINDOW_MS + 1_000;

		assert_eq!(first_gesture(&mut guard, BOOT, later, false), None);
		assert_eq!(
			first_gesture(&mut guard, later, later + 60_000, true),
			Some((later + 1_000, Gesture::PowerOff))
		);
	}
}
