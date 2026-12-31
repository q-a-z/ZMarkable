//! Encoding of the A/B slot state in SNVS_LPGPR0, as SPL and the stock
//! firmware use it: `board/reMarkable/common/imx8m/lpgpr.h` in U-Boot.
//! Pure logic, so it is tested on the host.

/// Bits 4-5: the active root partition.
const ROOT_PART_MASK: u32 = 3 << 4;
const ROOT_PART_A: u32 = 1 << 4;
const ROOT_PART_B: u32 = 2 << 4;
/// Bits 6-7 and 8-9: boots of each slot that went unacknowledged.  SPL
/// starts the other slot once a counter reaches ROOT_ERROR_MAX, which is 3
/// and fills the whole counter.
const ROOT_A_ERR_CNT_MASK: u32 = 3 << 6;
const ROOT_B_ERR_CNT_MASK: u32 = 3 << 8;
/// SWU_APPLIED: the slot holds a new system that failed to boot.  SPL then
/// starts the other slot as usual, instead of toggling ROOT_PART_FALLBACK and
/// starting it in rescue mode.
const SWU_APPLIED: u32 = 1 << 22;

/// The counter of the active slot, or `None` if it is neither A nor B.
fn active_counter_mask(lpgpr0: u32) -> Option<u32> {
	match lpgpr0 & ROOT_PART_MASK {
		ROOT_PART_A => Some(ROOT_A_ERR_CNT_MASK),
		ROOT_PART_B => Some(ROOT_B_ERR_CNT_MASK),
		_ => None,
	}
}

/// The value of SNVS_LPGPR0 that acknowledges the boot of the active slot to
/// SPL, or `None` if the active slot is neither A nor B.
/// The letter of the slot the boot loader started from, if it says.
pub fn active_slot(lpgpr0: u32) -> Option<&'static str> {
	match lpgpr0 & ROOT_PART_MASK {
		ROOT_PART_A => Some("A"),
		ROOT_PART_B => Some("B"),
		_ => None,
	}
}

pub fn acknowledged_slot_value(lpgpr0: u32) -> Option<u32> {
	Some(lpgpr0 & !active_counter_mask(lpgpr0)?)
}

/// The value of SNVS_LPGPR0 that makes SPL start the other slot in normal
/// mode on the next boot, or `None` if the active slot is neither A nor B.
pub fn failed_slot_value(lpgpr0: u32) -> Option<u32> {
	Some(lpgpr0 | SWU_APPLIED | active_counter_mask(lpgpr0)?)
}

#[cfg(test)]
mod tests {
	use super::*;

	const A_ACTIVE: u32 = 0x10;
	const B_ACTIVE: u32 = 0x20;
	/// ROOT_PART_FALLBACK in U-Boot: starts the stock system in rescue mode.
	const RESCUE: u32 = 1 << 23;

	#[test]
	fn slot_a_fails_through_its_own_counter() {
		assert_eq!(failed_slot_value(A_ACTIVE), Some(0x40_00d0));
		// The counter of slot B is kept.
		assert_eq!(failed_slot_value(A_ACTIVE | (1 << 8)), Some(0x40_01d0));
	}

	#[test]
	fn slot_b_fails_through_its_own_counter() {
		assert_eq!(failed_slot_value(B_ACTIVE), Some(0x40_0320));
		// The counter of slot A is kept.
		assert_eq!(failed_slot_value(B_ACTIVE | (2 << 6)), Some(0x40_03a0));
	}

	#[test]
	fn failed_counter_replaces_the_old_one() {
		assert_eq!(failed_slot_value(A_ACTIVE | (1 << 6)), Some(0x40_00d0));
		assert_eq!(failed_slot_value(B_ACTIVE | (1 << 8)), Some(0x40_0320));
	}

	#[test]
	fn other_slot_starts_in_normal_mode() {
		// The rescue flag is left alone: SPL clears SWU_APPLIED instead.
		assert_eq!(failed_slot_value(A_ACTIVE | RESCUE), Some(0xc0_00d0));
	}

	#[test]
	fn slot_acknowledges_through_its_own_counter() {
		assert_eq!(
			acknowledged_slot_value(A_ACTIVE | ROOT_A_ERR_CNT_MASK),
			Some(A_ACTIVE)
		);
		// The counter of slot B is kept.
		assert_eq!(
			acknowledged_slot_value(A_ACTIVE | ROOT_B_ERR_CNT_MASK),
			Some(A_ACTIVE | ROOT_B_ERR_CNT_MASK)
		);
	}

	#[test]
	fn the_slot_the_boot_loader_started_is_named() {
		assert_eq!(active_slot(A_ACTIVE), Some("A"));
		assert_eq!(active_slot(B_ACTIVE | RESCUE), Some("B"));
		assert_eq!(active_slot(ROOT_B_ERR_CNT_MASK), None);
	}

	#[test]
	fn unknown_slot_changes_nothing() {
		assert_eq!(acknowledged_slot_value(ROOT_B_ERR_CNT_MASK), None);
		assert_eq!(failed_slot_value(ROOT_B_ERR_CNT_MASK), None);
	}

	#[test]
	fn no_other_bits_change() {
		let counters = ROOT_A_ERR_CNT_MASK | ROOT_B_ERR_CNT_MASK;

		for bits in [0x1234_5678, 0xffff_fff0, 0, 0x5555_5555] {
			for active in [A_ACTIVE, B_ACTIVE] {
				let lpgpr0 = (bits & !ROOT_PART_MASK) | active;
				let acknowledged = acknowledged_slot_value(lpgpr0).unwrap();
				let failed = failed_slot_value(lpgpr0).unwrap();

				// Only the counter of the active slot is replaced.
				assert_eq!(acknowledged & !counters, lpgpr0 & !counters);
				assert_eq!(
					failed & !(counters | SWU_APPLIED),
					lpgpr0 & !(counters | SWU_APPLIED)
				);
			}
		}
	}
}
