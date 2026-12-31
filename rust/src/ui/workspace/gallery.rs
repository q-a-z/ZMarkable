use super::controls::{list, pen, search};
use super::*;
pub(super) const CARD: i32 = 382;
impl Shell {
	pub(super) fn gallery_header(&self, c: &mut Canvas, page: Page, _info: &Info, l: Live) {
		c.clear();
		super::super::marks::draw(c, 125, 94, 75);
		for (i, s) in TABS.iter().enumerate() {
			let x = [232, 453, 692, 967][i];
			if SPACES[i] == page {
				head(c, x, 111, s);
				self.accent(c, x, 135, BOLD.width(s, -1))
			} else {
				body(c, x, 111, s)
			}
		}
		text::draw_right(&LABEL, c, crate::ui::RIGHT, 106, "Settings", 255);
		rule(c, crate::ui::EDGE, 171, crate::ui::INNER);
		pen(c, 93, 222);
		head(c, 166, 272, "Note");
		list(c, 383, 235);
		body(c, 453, 271, "Drafts");
		if self.menu == Menu::Drafts {
			c.fill_rect(383, 300, 200, 5, 255);
		}
		if page == Page::Home {
			label(c, 630, 265, "Local notes");
		} else if settings::get(settings::PEN_LEVEL) == 0 && (-1..=100).contains(&l.pen) {
			let mut v = Line::new();
			if l.pen < 0 {
				let _ = write!(v, "Pen --");
			} else {
				let _ = write!(v, "Pen {}%", l.pen);
			}
			label(c, 657, 265, v.as_str());
		}
		label(
			c,
			888,
			265,
			if l.radio.wifi >= 2 {
				"Wi-Fi"
			} else {
				"Wi-Fi –"
			},
		);
		label(c, 1021, 265, if l.radio.bt >= 2 { "BT" } else { "BT –" });
		search(c, 1150, 251);
		label(c, 1194, 265, "Find");
		label(c, 1312, 265, "+ New");
		rule(c, crate::ui::EDGE, 348, crate::ui::INNER);
	}
	pub(super) fn header_tap(&mut self, page: Page, x: i32, y: i32, b: &mut Browser) -> Action {
		use Action::*;
		if y < 65 && x >= 197 {
			return if (1110..1340).contains(&x) {
				RadioTab(if x < 1225 { 1 } else { 2 })
			} else {
				None
			};
		}
		if y < 171 {
			return match x {
				0..=196 => Show(Page::Dashboard),
				197..=1100 => Show(SPACES[[420, 653, 928].partition_point(|&v| x >= v)]),
				1390.. => Show(Page::Settings),
				_ => None,
			};
		}
		match x {
			0..=332 => self.continue_draft(page),
			333..=616 => {
				self.draft_menu();
				Show(page)
			}
			617..=849 if page == Page::Home => {
				self.show_notes(true);
				Show(page)
			}
			850..=997 => RadioTab(1),
			998..=1100 => RadioTab(2),
			1101..=1290 => {
				b.search();
				Show(Page::Home)
			}
			1291..=1434 => {
				self.menu = Menu::New;
				Show(page)
			}
			_ => None,
		}
	}
	pub(super) fn ordered(&self, n: usize) -> Option<u32> {
		let last = self.data[10] as u32;
		let mask = self.draft_mask.max(0) as u32;
		[1, 0]
			.into_iter()
			.flat_map(|pin| {
				core::iter::once(last)
					.chain((0..31).filter(move |&i| i != last))
					.filter(move |&i| {
						i < 31
							&& mask & (1 << i) != 0
							&& self.notes.list.rows[i as usize].pin == pin
					})
			})
			.nth(n)
	}
	pub(super) fn gallery(&mut self, c: &mut Canvas) {
		if matches!(
			self.notes.dialog,
			Some(notes::Dialog::Rename | notes::Dialog::Delete)
		) {
			self.note_dialog(c);
			return;
		}
		let count = self.draft_mask.max(0).count_ones() as usize;
		let h = if count > 3 { 640 } else { 540 };
		super::super::dialog::surface(c, 52, 280, 1516, h + 70);
		head(
			c,
			90,
			361,
			if self.notes.local {
				"Local notes"
			} else {
				"Drafts"
			},
		);
		crate::ui::solid::CLOSE.draw(c, 1491, 340);
		if self.draft_mask < 0 {
			body(c, 90, 544, "Cannot read drafts");
			return;
		}
		for r in 0..3 {
			let Some(id) = self.ordered(self.draft_page * 3 + r) else {
				break;
			};
			let x = 90 + CARD * r as i32;
			outline(c, x, 418, 290, 319);
			if self.preview_note(id) {
				c.preview(x + 19, 423, 252, 308, &self.thumbnail);
			} else {
				label(c, x + 25, 590, "Unavailable");
			}
			let name = self.note_name(id);
			clipped(c, x, 808, 197, name.as_str());
			crate::ui::solid::MORE.draw(c, x + 251, 797);
			if self.notes.list.rows[id as usize].pin != 0 {
				label(c, x, 866, "Pinned");
			}
			if !self.notes.local && id == self.data[10] as u32 {
				c.fill_rect(x, 418, 290, 7, 255);
			}
		}
		let x = 1239;
		if self.notes.local {
			label(c, 495, 359, "On this device");

			if count == 0 {
				body(c, 90, 540, "Save a draft to see it here.");
			}
		} else if count < 10 {
			outline(c, x, 418, 290, 319);
			crate::ui::solid::PLUS.draw(c, x + 145, 578);
			body(c, x, 815, "New note");
		} else {
			label(c, x, 574, "10 of 10 used");
			label(c, x, 650, "Save a draft");
		}
		if let Some(msg) = self.notes.message {
			clear(c, 75, 365, 1470, 48);
			label(c, 90, 398, msg);
		}
		if count > 3 && self.notes.dialog.is_none() {
			if self.draft_page > 0 {
				controls::arrow(c, 90, 928);
				label(c, 158, 941, "Previous");
			}
			let mut v = Line::new();
			let _ = write!(v, "{} / {}", self.draft_page + 1, count.div_ceil(3));
			text::draw_centered(&LABEL, c, 810, 941, v.as_str(), 0, 255);
			if self.draft_page + 1 < count.div_ceil(3) {
				text::draw_right(&LABEL, c, 1476, 941, "Next", 255);
				controls::chevron(c, 1507, 929);
			}
		}
		if self.notes.dialog == Some(notes::Dialog::Menu) {
			self.note_actions(c);
		}
	}
	pub(super) fn gallery_tap(&mut self, x: i32, y: i32, page: Page) -> Action {
		let count = self.draft_mask.max(0).count_ones() as usize;
		if self.notes.dialog.is_some() {
			return self.note_dialog_tap(x, y, page);
		}
		if self.draft_mask >= 0 && (385..855).contains(&y) && (44..1575).contains(&x) {
			let r = ((x - 44) / CARD) as usize;
			if r == 3 && !self.notes.local && count < 10 {
				return self.new_draft(page);
			}
			if r < 3
				&& let Some(slot) = self.ordered(self.draft_page * 3 + r)
			{
				if y >= 742 && x >= 90 + CARD * r as i32 + 199 {
					self.open_note_menu(slot, 90 + CARD * r as i32 + 251);
					return Action::Show(page);
				}
				return self.select_draft(slot, page);
			}
		} else if count > 3 && (855..990).contains(&y) {
			if x < 500 {
				self.draft_page = self.draft_page.saturating_sub(1)
			}
			if x > 1120 && self.draft_page + 1 < count.div_ceil(3) {
				self.draft_page += 1;
			}
			return Action::Show(page);
		}
		self.menu = Menu::Closed;
		Action::Show(page)
	}
}
