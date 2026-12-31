//! SNVS registers used by the stock A/B slot scheme and the power button.
//!
//! Register layout from U-Boot: `board/reMarkable/common/pwrbutton.c` for the
//! button and `board/reMarkable/common/imx8m/lpgpr.h` for the slot state.

use crate::{slot, zephyr};

/// Size of the SNVS register block, one page.
const SNVS_SIZE: usize = 0x1000;
/// SNVS_BASE_ADDR in U-Boot.
const SNVS_BASE: usize = 0x3037_0000;

/// High power state register.
const HPSR: usize = 0x14;
/// SNVS_HPSR_BTN in U-Boot.
const HPSR_BUTTON: u32 = 1 << 6;

/// Low power general purpose register 0, holds the slot state.
const LPGPR0: usize = 0x90;

pub struct Snvs {
	base: usize,
}

impl Snvs {
	pub fn new() -> Self {
		Self {
			base: zephyr::map_device(SNVS_BASE, SNVS_SIZE),
		}
	}

	fn read(&self, reg: usize) -> u32 {
		// SAFETY: `reg` is a valid offset into the mapped SNVS block.
		unsafe { core::ptr::read_volatile(self.base.wrapping_add(reg) as *const u32) }
	}

	fn write(&mut self, reg: usize, value: u32) {
		// SAFETY: `reg` is a valid offset into the mapped SNVS block.
		unsafe { core::ptr::write_volatile(self.base.wrapping_add(reg) as *mut u32, value) }
	}

	/// Read-only SNVS low-power RTC, 47-bit counter at 32768 Hz.
	pub fn utc(&self) -> u32 {
		let read = || (((self.read(0x50) & 0x7fff) as u64) << 32) | self.read(0x54) as u64;
		let mut last = read();
		for _ in 0..8 {
			let t = read();
			if t.wrapping_sub(last) <= 32 {
				return (t >> 15) as u32;
			}
			last = t;
		}
		0
	}
	/// Whether the power button is currently pressed.
	pub fn power_button_pressed(&self) -> bool {
		self.read(HPSR) & HPSR_BUTTON != 0
	}

	/// The slot the boot loader started from, "A" or "B", if it says.
	pub fn active_slot(&self) -> Option<&'static str> {
		slot::active_slot(self.read(LPGPR0))
	}

	/// Stop SPL from counting this boot as failed.
	pub fn ack_boot(&mut self) {
		if let Some(lpgpr0) = slot::acknowledged_slot_value(self.read(LPGPR0)) {
			self.write(LPGPR0, lpgpr0);
		}
	}

	/// Make SPL switch to the other slot on the next boot.
	pub fn mark_active_slot_failed(&mut self) {
		if let Some(lpgpr0) = slot::failed_slot_value(self.read(LPGPR0)) {
			self.write(LPGPR0, lpgpr0);
		}
	}
}
