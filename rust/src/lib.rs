//! Stage 1 of ferrari-os: proof that the image boots through the stock U-Boot.
//!
//! There is no console yet, so the power button is the only input, and the
//! status LED and the state of the A/B slots are the only outputs:
//!
//! * The AW99703 frontlight stays off during normal startup.
//! * The boot is acknowledged, which stops SPL from counting it as failed,
//!   only once the image has run for longer than the watchdog timeout
//!   [`WATCHDOG_TIMEOUT_MS`] and the kernel has woken the main thread up
//!   [`SELFCHECK_POLLS`] times.  Anything that hangs or crashes before that
//!   makes SPL start the stock firmware from the other slot after a few
//!   boots.
//! * Holding the button for [`guard::FALLBACK_HOLD_MS`] during the first
//!   [`guard::FALLBACK_WINDOW_MS`] marks the active slot as failed and powers
//!   off.  SPL then starts the other slot on the next boot, and that slot
//!   holds the stock firmware.
//! * Holding the button for [`guard::POWEROFF_HOLD_MS`] later just powers off,
//!   so the tablet can be switched off without waiting for the battery.
//! * The panel shows the logo and then the home screen, see [`display`].
//! * Otherwise the system idles.
//!
//! The stock boot loader arms a hardware watchdog that resets the tablet
//! after [`WATCHDOG_TIMEOUT_MS`], so the image services it all the time.  A
//! reset before the acknowledgement is just another failed boot; after it,
//! the automatic fallback is disarmed for as long as the tablet is on, so
//! the fallback gesture has to keep working whatever happens.  The panic
//! handler exists for that.
//!
//! [`guard`] and [`slot`] are pure and tested on the host with tools/test.sh.
//! The rest of this file needs the tablet and is left out of the tests.

#![cfg_attr(not(test), no_std)]

mod guard;
mod power;
mod slot;
mod ui;

#[cfg(not(test))]
mod display;

#[cfg(not(test))]
mod led;

#[cfg(not(test))]
mod snvs;

#[cfg(not(test))]
mod wdog;

#[cfg(not(test))]
mod zephyr;

/// How many times the kernel has to wake the main thread up before the boot
/// is acknowledged.
#[cfg(not(test))]
const SELFCHECK_POLLS: i64 = 10;

/// CONFIG_WATCHDOG_TIMEOUT_MSECS of the stock boot loader.
#[cfg(not(test))]
const WATCHDOG_TIMEOUT_MS: i64 = 10_000;

#[cfg(not(test))]
#[unsafe(no_mangle)]
extern "C" fn rust_main() -> ! {
	use guard::{Gesture, Guard, POLL_MS};
	use led::Led;
	use snvs::Snvs;
	use wdog::Watchdog;

	if let Some(stage) = zephyr::probe_stage() {
		probe(stage);
	}

	// The watchdog has counted since the boot loader serviced it the last time.
	let watchdog = Watchdog::new();
	watchdog.kick();

	// Initialise the shared frontlight without flashing it.
	let led = Led::new();

	let mut snvs = Snvs::new();
	let auto_return_ms = zephyr::auto_return_ms();
	let started = zephyr::uptime_ms();

	// Acknowledge the boot only once the kernel has woken this thread up a
	// few times.  Until then a hang counts as a failed boot and SPL starts
	// the stock firmware from the other slot after a few boots.
	for _ in 0..SELFCHECK_POLLS {
		zephyr::sleep_ms(POLL_MS);
	}
	if zephyr::uptime_ms().saturating_sub(started) < SELFCHECK_POLLS * POLL_MS / 2 {
		// The clock does not run, so nothing after this point can be
		// trusted.  The boot stays unacknowledged, and the watchdog is
		// left to reset the tablet.  The light stays on while it runs.
		led.set(true);
		loop {
			zephyr::sleep_ms(POLL_MS);
		}
	}

	// Only an image that has kept the watchdog at bay for a whole timeout is
	// acknowledged.  Otherwise the tablet would reset on and on with nothing
	// left to bring the stock firmware back.
	while zephyr::uptime_ms().saturating_sub(started) <= WATCHDOG_TIMEOUT_MS {
		zephyr::sleep_ms(POLL_MS);
		watchdog.kick();
	}

	unsafe extern "C" { fn launcher_policy() -> i32; }
	let mut policy = 0;
	if snvs.active_slot() == Some("B") && unsafe { launcher_policy() } == 1 {
		snvs.mark_active_slot_failed();
		policy = 1;
	} else {
		snvs.ack_boot();
	}

	// The shell of the console drives the display alone in its build: the
	// boot sequence would only meet its commands on the same lines.
	if !zephyr::shell_image() {
		display::start(&watchdog);
	}

	let mut guard = Guard::new(zephyr::uptime_ms());
	let mut keys = power::Keys::default();

	loop {
		watchdog.kick();

		let now = zephyr::uptime_ms();

		if auto_return_ms > 0 && now.saturating_sub(started) >= auto_return_ms {
			// A diagnostic image, see probe().
			led.pulse(800, 0);
			snvs.mark_active_slot_failed();
			zephyr::reset();
		}

		// Only change the boot target after verified settings commit.
		let next = unsafe { launcher_policy() };
		if next != policy && next != 0 && snvs.active_slot() == Some("B") {
			if next == 1 { snvs.mark_active_slot_failed(); }
			else { snvs.ack_boot(); }
			policy = next;
		}
		let pressed = snvs.power_button_pressed();
		keys.poll(now, pressed);
		let gesture = guard.poll(now, pressed);

		match gesture {
			Some(Gesture::FallbackToStock) => {
				led.pulse(800, 0);
				snvs.mark_active_slot_failed();
				zephyr::poweroff();
			}
			Some(Gesture::PowerOff) => {
				led.pulse(800, 0);
				zephyr::poweroff();
			}
			None => zephyr::sleep_ms(POLL_MS),
		}
	}
}

/// Go back to the stock firmware: mark the active slot as failed, so that
/// SPL starts the other slot on the next boot, and reset the tablet.  The
/// command shell of the image offers this as `reboot`, see
/// app/src/ferrari_cmds.c.
#[cfg(not(test))]
#[unsafe(no_mangle)]
extern "C" fn ferrari_return_to_stock() -> ! {
	use snvs::Snvs;

	let mut snvs = Snvs::new();

	snvs.mark_active_slot_failed();

	zephyr::reset()
}

/// Diagnostic image for the first boots on the tablet: get as far as `stage`
/// and go back to the stock firmware right away.  Started from the second
/// slot, the time until the tablet is back then tells whether it got there,
/// see app/src/probe.c.
#[cfg(not(test))]
fn probe(stage: zephyr::ProbeStage) -> ! {
	use guard::POLL_MS;
	use snvs::Snvs;
	use zephyr::ProbeStage;

	match stage {
		// Nothing is known to work yet: reset without touching the slot, so
		// that this counts as a failed boot.
		ProbeStage::Main => {}
		ProbeStage::Mapped => {
			let mut snvs = Snvs::new();

			snvs.mark_active_slot_failed();
		}
		// A pause makes this stage tell from the previous one by time.
		ProbeStage::Timer => {
			let mut snvs = Snvs::new();

			for _ in 0..SELFCHECK_POLLS {
				zephyr::sleep_ms(POLL_MS);
			}

			zephyr::busy_wait_ms(4_000);
			snvs.mark_active_slot_failed();
		}
	}

	zephyr::reset()
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
	use guard::{FALLBACK_HOLD_MS, Hold, POLL_MS};
	use snvs::Snvs;
	use wdog::Watchdog;

	// Nothing here can report the panic.  Whatever went wrong, holding the
	// button for the fallback gesture has to keep working.
	let watchdog = Watchdog::new();
	let mut snvs = Snvs::new();
	let mut hold = Hold::new();

	loop {
		watchdog.kick();

		let now = zephyr::uptime_ms();

		if hold.held_ms(now, snvs.power_button_pressed()) >= FALLBACK_HOLD_MS {
			snvs.mark_active_slot_failed();
			zephyr::poweroff();
		}

		zephyr::sleep_ms(POLL_MS);
	}
}
