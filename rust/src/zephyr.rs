//! The Zephyr functions the Rust part uses.  They are reached through the
//! plain C wrappers in `app/src/main.c`, so only integers cross the boundary.

use core::ffi::c_int;

unsafe extern "C" {
	fn ferrari_uptime_ms() -> i64;
	fn ferrari_sleep_ms(ms: c_int);
	fn ferrari_busy_wait_ms(ms: c_int);
	fn ferrari_map_device(phys_addr: usize, size: usize) -> usize;
	fn ferrari_poweroff();
	fn ferrari_reset();
	fn ferrari_auto_return_ms() -> i32;
	fn ferrari_shell_image() -> c_int;
	fn ferrari_probe_stage() -> c_int;
	fn ferrari_logo_fpga(step: *mut c_int) -> c_int;
	fn ferrari_logo_pmic(step: *mut c_int) -> c_int;
	fn ferrari_panel_bring_up(step: *mut c_int) -> c_int;
	fn ferrari_panel_update_begin(step: *mut c_int) -> c_int;
	fn ferrari_panel_update_frame(frame: *const u32, repeat: u32) -> c_int;
	fn ferrari_panel_update_end() -> c_int;
	fn ferrari_battery(percent: *mut c_int, voltage_mv: *mut c_int) -> c_int;
	fn ferrari_display_take() -> c_int;
	static logo_waveform_table: u8;
	static logo_waveform_table_end: u8;
	fn ferrari_display_give();
}

/// What the fuel gauge says of the battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
	/// The charge, in percent.
	pub charge_percent: u8,
	/// The voltage of the pack, in millivolts.
	pub voltage_mv: u32,
}

impl Battery {
	/// Read the fuel gauge, if it answers.
	pub fn read() -> Option<Self> {
		let mut percent = 0;
		let mut voltage_mv = 0;

		// SAFETY: plain functions with room for what they write.
		(unsafe { ferrari_battery(&mut percent, &mut voltage_mv) } == 0).then_some(Self {
			charge_percent: percent.clamp(0, 100) as u8,
			voltage_mv: voltage_mv.max(0) as u32,
		})
	}
}

/// Program the display bridge FPGA, see logo.c.  Fails when it does
/// not come out programmed.
pub fn logo_fpga() -> Result<(), i32> {
	let mut step = 0;

	// SAFETY: plain function with room for what it writes.
	(unsafe { ferrari_logo_fpga(&mut step) } == 0)
		.then_some(())
		.ok_or(step)
}

/// Set the PMIC of the panel up, see logo.c.
pub fn logo_pmic() -> Result<(), i32> {
	let mut step = 0;

	// SAFETY: plain function with room for what it writes.
	(unsafe { ferrari_logo_pmic(&mut step) } == 0)
		.then_some(())
		.ok_or(step)
}

/// Bring the pipeline of the panel up to where it can take a frame,
/// see logo.c.
pub fn panel_bring_up() -> Result<(), i32> {
	let mut step = 0;

	// SAFETY: plain function with room for what it writes.
	(unsafe { ferrari_panel_bring_up(&mut step) } == 0)
		.then_some(())
		.ok_or(step)
}

/// The waveform file of the panel, as the image embeds it.
pub fn waveform() -> &'static [u8] {
	// SAFETY: the two symbols bound one object that never moves and
	// never changes, the end one past its last byte.
	unsafe {
		let from = core::ptr::addr_of!(logo_waveform_table);
		let to = core::ptr::addr_of!(logo_waveform_table_end);

		core::slice::from_raw_parts(from, to as usize - from as usize)
	}
}

/// Bring the panel up for an update of many frames, see logo.c.  The
/// steps are those of a single-picture update.
pub fn panel_update_begin() -> Result<(), i32> {
	let mut step = 0;

	// SAFETY: plain function with room for what it writes.
	(unsafe { ferrari_panel_update_begin(&mut step) } == 0)
		.then_some(())
		.ok_or(step)
}

/// The display owner keeps both DMA buffers alive until panel_update_end.
pub fn panel_update_frame(frame: &[u32; crate::ui::encode::WORDS], repeat: u32) -> Result<(), i32> {
	(unsafe { ferrari_panel_update_frame(frame.as_ptr(), repeat) } == 0)
		.then_some(())
		.ok_or(-501)
}

/// Drain both blank frames and put the panel to rest.
pub fn panel_update_end() -> Result<(), i32> {
	(unsafe { ferrari_panel_update_end() } == 0)
		.then_some(())
		.ok_or(-502)
}

/// Take the display hardware for the calling thread, see logo.c.
/// Fails when another thread has it: the shell of a diagnostic image
/// while it runs one of its display commands.
pub fn display_take() -> Result<(), i32> {
	// SAFETY: plain function without preconditions.
	(unsafe { ferrari_display_take() } == 0)
		.then_some(())
		.ok_or(-16)
}

/// Give the display hardware back, see [`display_take`].
pub fn display_give() {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_display_give() };
}

/// Milliseconds since boot.
pub fn uptime_ms() -> i64 {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_uptime_ms() }
}

/// Sleep for at least `ms` milliseconds.
pub fn sleep_ms(ms: i64) {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_sleep_ms(ms.clamp(0, i32::MAX as i64) as c_int) }
}

/// Wait for about `ms` milliseconds without sleeping.
pub fn busy_wait_ms(ms: i64) {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_busy_wait_ms(ms.clamp(0, i32::MAX as i64) as c_int) }
}

/// Map a physical device region and return the address to access it through.
pub fn map_device(phys_addr: usize, size: usize) -> usize {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_map_device(phys_addr, size) }
}

/// Switch the tablet off.  Does not return.
pub fn poweroff() -> ! {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_poweroff() };

	unreachable!("ferrari_poweroff() must not return")
}

/// Reset the tablet.  Does not return.
pub fn reset() -> ! {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_reset() };

	unreachable!("ferrari_reset() must not return")
}

/// After how many milliseconds a diagnostic image goes back to the stock
/// firmware, or 0 for the image itself.
pub fn auto_return_ms() -> i64 {
	// SAFETY: plain function without preconditions.
	i64::from(unsafe { ferrari_auto_return_ms() })
}

/// Whether the shell of the console is the only one to drive the display
/// in this build.
pub fn shell_image() -> bool {
	// SAFETY: plain function without preconditions.
	unsafe { ferrari_shell_image() != 0 }
}

/// How far a diagnostic image has to get before it goes back, or `None`.
pub fn probe_stage() -> Option<ProbeStage> {
	// SAFETY: plain function without preconditions.
	match unsafe { ferrari_probe_stage() } {
		0 => Some(ProbeStage::Main),
		1 => Some(ProbeStage::Mapped),
		2 => Some(ProbeStage::Timer),
		_ => None,
	}
}

/// How far a diagnostic image has to get, see [`probe`].
#[derive(Debug, PartialEq, Eq)]
pub enum ProbeStage {
	/// The Rust part has been entered.
	Main,
	/// The slot-state registers can be mapped and written.
	Mapped,
	/// ... and the kernel clock wakes the thread up.
	Timer,
}
