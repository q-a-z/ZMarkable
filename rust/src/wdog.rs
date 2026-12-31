//! The watchdog timer of the tablet.  The stock boot loader arms it with a
//! timeout of ten seconds and the stock system keeps servicing it, so the
//! image has to do the same.

use crate::zephyr;

/// WDOG1_BASE_ADDR in U-Boot: the watchdog the stock boot loader arms.
const WDOG1_BASE: usize = 0x3028_0000;
/// Size of the register block, one page.
const WDOG1_SIZE: usize = 0x1000;
/// Service register.
const WSR: usize = 0x02;

pub struct Watchdog {
	base: usize,
}

impl Watchdog {
	pub fn new() -> Self {
		Self {
			base: zephyr::map_device(WDOG1_BASE, WDOG1_SIZE),
		}
	}

	/// Restart the timeout.
	pub fn kick(&self) {
		// SAFETY: the service register is a 16-bit register of the mapped block.
		unsafe {
			core::ptr::write_volatile((self.base + WSR) as *mut u16, 0x5555);
			core::ptr::write_volatile((self.base + WSR) as *mut u16, 0xaaaa);
		}
	}
}
