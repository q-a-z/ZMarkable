// Opt-in review boot. Display owner only. No injected gestures or document writes.
unsafe extern "C" {
	fn audit_frame(src: *const u8, id: u32) -> i32;
	fn cloud_kind(i: u32) -> u32;
	fn cloud_info(p: *mut i32);
}
impl Writing {
	fn audit(&mut self, d: &mut Display) -> Result<(), i32> {
		let mut state = [0; 6];
		for _ in 0..100 {
			unsafe { cloud_info(state.as_mut_ptr()) };
			if state[4] > 0 && state[5] == 0 {
				break;
			}
			zephyr::sleep_ms(100);
		}
		for id in 1..=31 {
			if id == 25 {
				d.browser.navigate(Target::Exit, false);
			}
			if id == 29 || id == 30 {
				d.picker.open(if id == 29 { 1 } else { 2 });
			}
			crate::power::activity(zephyr::uptime_ms());
			d.shell.audit_set(id);
			d.quick.shown = id == 3;
			if id == 3 {
				d.quick.place(1490)
			}
			d.settings = match id {
				27 => SettingsPanel::Clock,
				28 => SettingsPanel::Choose(crate::ui::settings::OFFSET),
				31 => SettingsPanel::Tools,
				14 => SettingsPanel::Display,
				15 => SettingsPanel::Writing,
				16 => SettingsPanel::Power,
				17 => SettingsPanel::Reading,
				18 if state[3] != 0 => SettingsPanel::Cloud(crate::ui::cloud::Form::at(0)),
				_ => SettingsPanel::Index,
			};
			let page = match id {
				5 | 6 | 8 | 22..=24 => Page::Home,
				9 => Page::Day,
				10..=12 => Page::Apps,
				13..=18 | 25..=28 | 31 => Page::Settings,
				29 | 30 => Page::Wireless,
				_ => Page::Dashboard,
			};
			if id == 22 || id == 24 {
				let kind = if id == 22 { 3 } else { 4 };
				if let Some(i) =
					(0..state[4].max(0) as u32).find(|i| unsafe { cloud_kind(*i) == kind })
				{
					d.browser.open(i, 0);
				}
			}
			if id == 23 {
				d.browser.reader_menu = true;
			}
			if (19..=21).contains(&id) {
				let live = d.live();
				let mut c = Canvas::new(&mut d.grey, WIDTH, HEIGHT);
				c.clear();
				screens::writing_header(&mut c, 0, false);
				screens::note_action(&mut c, false);
				screens::canvas_scale(&mut c, 256);
				crate::ui::status::draw(
					&mut c,
					live,
					zephyr::Battery::read().map(|b| b.charge_percent),
				);
				apply(&mut c, View::Note);
				apply(&mut c, View::Status);
				self.side.draw(false);
				apply(
					&mut Canvas::new(&mut self.side.0, screens::SIDE_W, screens::SIDE_H),
					View::Toolbar,
				);
				self.side.swap(&mut d.grey);
				let mut c = Canvas::new(&mut d.grey, WIDTH, HEIGHT);
				if id == 20 {
					d.shell.tools(&mut c);
					apply(&mut c, View::Tools);
				}
				if id == 21 {
					crate::ui::paper::Picker::new(true, 0).draw(&mut c);
					apply(&mut c, View::Templates);
				}
				d.refresh.present(
					&d.grey,
					&mut Driver {
						started: None,
						frames: 0,
					},
				)?;
			} else {
				d.show(page)?;
				if id == 6 {
					// Cached covers may be queued serially by the library worker.
					for _ in 0..70 {
						zephyr::sleep_ms(200);
						unsafe { cloud_info(state.as_mut_ptr()) };
						if state[5] == 0 {
							d.show(page)?;
							unsafe { cloud_info(state.as_mut_ptr()) };
							if state[5] == 0 {
								break;
							}
						}
					}
				}
				if id == 22 || id == 24 {
					for _ in 0..80 {
						if d.browser.rendered_page().is_some() {
							break;
						}
						zephyr::sleep_ms(160);
						d.show(page)?;
					}
				}
			}
			let rc = unsafe { audit_frame(d.grey.as_ptr(), id) };
			if rc != 0 {
				break;
			}
		}
		d.browser.navigate(Target::Exit, false);
		d.shell.audit_set(0);
		d.picker.open(1);
		d.settings = SettingsPanel::Index;
		d.quick.shown = false;
		Ok(())
	}
}
