// Diagnostic boot only. Run before normal display handling so the single reader
// and its page buffer cannot be displaced by Home thumbnail requests.
unsafe extern "C" {
	fn audit_record(id: u32, kind: u32, page: u32, result: i32, ms: u32, pixels: *const u8);
	fn cloud_info(p: *mut i32);
	fn cloud_kind(i: u32) -> u32;
	fn cloud_open_page(i: u32, p: u32) -> i32;
	fn cloud_paint_page(i: u32, p: u32, dst: *mut u8) -> i32;
	fn notes_catalog(out: *mut u32) -> i32;
}
impl Writing {
	fn audit(&mut self, d: &mut Display) -> Result<(), i32> {
		let mut state = [0; 6];
		for _ in 0..600 {
			unsafe { cloud_info(state.as_mut_ptr()) };
			if state[0] == 1 && state[4] > 0 && state[5] == 0 {
				break;
			}
			zephyr::sleep_ms(100);
		}
		let null = core::ptr::null();
		for i in 0..state[4].max(0) as u32 {
			let k = unsafe { cloud_kind(i) };
			if k == 1 {
				unsafe { audit_record(i, k, 0, 0, 0, null) };
				continue;
			}
			let mut page = 0;
			loop {
				let t = zephyr::uptime_ms();
				crate::power::activity(t);
				d.grey.fill(0);
				let mut queued = false;
				let count = loop {
					let rc = if queued {
						unsafe { cloud_paint_page(i, page, d.grey.as_mut_ptr()) }
					} else {
						unsafe { cloud_open_page(i, page) }
					};
					if !queued && rc == 0 {
						queued = true
					} else if !((queued && rc == -11) || (!queued && rc == -16)) {
						break rc;
					}
					if zephyr::uptime_ms() - t > 90000 {
						break -110;
					}
					zephyr::sleep_ms(10);
				};
				unsafe {
					audit_record(
						i,
						k,
						page + 1,
						count,
						(zephyr::uptime_ms() - t) as u32,
						if count > 0 { d.grey.as_ptr() } else { null },
					)
				};
				if count <= 0 || page + 1 >= count as u32 {
					break;
				}
				let n = count as u32;
				page = if n <= 8 {
					page + 1
				} else if page == 0 {
					n / 2
				} else {
					n - 1
				};
			}
		}
		let mut catalog = [0u32; 406];
		let status = unsafe { notes_catalog(catalog.as_mut_ptr()) };
		if status == 0 {
			for i in 0..31 {
				if catalog[2] & (1 << i) == 0 {
					continue;
				}
				self.draft.fill(0);
				d.grey.fill(0);
				let t = zephyr::uptime_ms();
				let mut rc = unsafe { notes_open(i, self.draft.as_mut_ptr()) };
				if rc == 0 {
					let paper = unsafe { notes_paper(i, -1) };
					if paper < 0 {
						rc = paper
					} else {
						unsafe {
							notes_camera(&mut self.ink.view);
							self.ink.paper.prepare(paper as u8, self.ink.view);
						}
						self.restore_sheet(&mut d.grey, 184 * WIDTH);
						rc = 1;
					}
				}
				unsafe {
					audit_record(
						i,
						5,
						1,
						rc,
						(zephyr::uptime_ms() - t) as u32,
						if rc > 0 { d.grey.as_ptr() } else { null },
					)
				}
			}
		}
		unsafe {
			audit_record(
				0,
				99,
				0,
				if status != 0 {
					status
				} else if state[4] <= 0 {
					-2
				} else {
					state[4]
				},
				0,
				null,
			)
		};
		Ok(())
	}
}
