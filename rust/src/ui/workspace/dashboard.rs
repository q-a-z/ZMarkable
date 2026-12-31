//! Text-only Home. Never ask the reader for a bitmap here.
use super::*;
use crate::ui::{EDGE, INNER};
const ACTIONS: i32 = 108;
const DRAFT: i32 = 292;
const COMMANDS: [&str; 4] = ["New note", "Drafts", "Search", "Library"];

// Keep extensions and revision numbers. Split only on UTF-8 boundaries.
fn parts(s: &str, w: i32) -> (&str, &str) {
	if BODY.width(s, -1) <= w {
		return (s, "");
	}
	let mut end = s.len();
	for (i, _) in s.char_indices().rev().take(12) {
		if BODY.width(&s[i..], -1) > w / 3 {
			break;
		}
		end = i;
	}
	let mut start = 0;
	for (i, _) in s[..end].char_indices() {
		if BODY.width(&s[..i], -1) + BODY.width("...", -1) + BODY.width(&s[end..], -1) > w {
			break;
		}
		start = i;
	}
	(&s[..start], &s[end..])
}
pub(super) fn filename(c: &mut Canvas, x: i32, y: i32, w: i32, name: &str) {
	let (a, b) = parts(
		if name.trim().is_empty() {
			"Untitled"
		} else {
			name
		},
		w,
	);
	body(c, x, y, a);
	if !b.is_empty() {
		let mid = x + BODY.width(a, -1);
		body(c, mid, y, "...");
		body(c, mid + BODY.width("...", -1), y, b)
	}
}
fn link(c: &mut Canvas, y: i32, s: &str) {
	text::draw_right(&BODY, c, 1532, y, s, 255);
	controls::chevron(c, 1564, y - 15);
}
impl Shell {
	pub(super) fn resume_slot(&self) -> Option<u32> {
		let last = self.data[10] as u32;
		if last < 31 && self.draft_mask > 0 && self.draft_mask & (1 << last) != 0 {
			Some(last)
		} else {
			self.ordered(0)
		}
	}
	pub(super) fn dock_home(&mut self, c: &mut Canvas) {
		// A gallery over Home owns its own catalog, page and selection.
		if self.menu == Menu::Closed {
			self.notes.local = false;
			self.reload_notes();
		}
		let y = ACTIONS + 96;
		for (j, s) in COMMANDS.iter().enumerate() {
			let x = EDGE + (j as i32 * INNER / 4) + (INNER / 4 - BODY.width(s, -1) - 78) / 2;
			match j {
				0 => controls::pen(c, x, y - 43),
				1 => controls::list(c, x, y - 33),
				2 => controls::search(c, x + 22, y - 18),
				_ => dock::icon(c, 1, x, y - 40),
			}
			body(c, x + 78, y, s);
		}
		rule(c, EDGE, 272, INNER);
		label(
			c,
			EDGE,
			DRAFT + 54,
			if self.draft_mask < 0 {
				"Drafts unavailable"
			} else if self.draft_mask.count_ones() >= 10 {
				"Resume draft   /   Drafts full"
			} else {
				"Resume draft"
			},
		);
		if let Some(slot) = self.resume_slot() {
			filename(c, EDGE, DRAFT + 135, 1070, self.note_name(slot).as_str());
			controls::chevron(c, 1124, DRAFT + 118);
		} else {
			label(
				c,
				EDGE,
				DRAFT + 130,
				if self.draft_mask < 0 {
					"Retry in Drafts"
				} else {
					"No drafts yet"
				},
			)
		}
		c.fill_rect(1190, DRAFT + 40, 2, 100, 255);
		link(c, DRAFT + 125, "Local notes");
		rule(c, EDGE, 478, INNER);
		head(c, EDGE, 556, NAMES[self.data[5] as usize]);
		crate::ui::solid::WIDGETS.draw(c, 1532 - BODY.width("Customize", 0) - 54, 536);
		link(c, 550, "Customize");
	}
	pub(super) fn dock_home_tap(&mut self, x: i32, y: i32, b: &mut Browser) -> Action {
		use Action::*;
		let page = Page::Dashboard;
		if !(EDGE..EDGE + INNER).contains(&x) {
			return None;
		}
		let dx = x - EDGE;
		if (ACTIONS..272).contains(&y) {
			let col = dx * 4 / INNER;
			if !(8..INNER / 4 - 8).contains(&(dx % (INNER / 4))) {
				return None;
			}
			match col {
				0 => return self.new_draft(page),
				1 => self.draft_menu(),
				2 => {
					b.search();
					return Show(Page::Home);
				}
				_ => return Show(Page::Home),
			}
			return Show(page);
		}
		if (DRAFT..470).contains(&y) {
			if x >= 1200 {
				self.show_notes(true);
				return Show(page);
			}
			if x < 1160 {
				if self.draft_mask < 0 {
					self.draft_menu();
					return Show(page);
				}
				if self.resume_slot().is_some() {
					return self.continue_draft(page);
				}
			}
			return None;
		}
		if (490..605).contains(&y) && x >= 1180 {
			self.edit_widgets();
			return Show(page);
		}
		self.home_touch(x, y, b)
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn shortcuts_and_margins() {
		let mut s = Shell::new();
		s.load();
		let mut b = Browser::new();
		for (x, y) in [
			(12, 150),
			(700, 80),
			(417, 177),
			(810, 660),
			(600, 420),
			(650, 535),
		] {
			assert_eq!(s.dock_home_tap(x, y, &mut b), Action::None);
		}
		assert_eq!(s.dock_home_tap(1410, 175, &mut b), Action::Show(Page::Home));
		s.flow();
		assert_eq!(s.dock_home_tap(205, 688, &mut b), Action::Show(Page::Home));
		assert_eq!(s.dock_home_tap(1010, 165, &mut b), Action::Show(Page::Home));
		assert_eq!(b.layout(), crate::ui::layout::View::Search);
		b.tap(210, 1700);
		assert!(b.plain());
		assert_eq!(s.dock_home_tap(116, 172, &mut b), Action::Write);
		s.draft_mask = 0b1010;
		s.data[10] = 3;
		assert_eq!(s.dock_home_tap(250, 401, &mut b), Action::Write);
		assert_eq!(s.draft_slot, 3);
		s.draft_mask = 1023;
		assert_eq!(
			s.dock_home_tap(130, 167, &mut b),
			Action::Show(Page::Dashboard)
		);
		assert!(s.menu == Menu::Drafts && !s.notes.local);
		assert_eq!(
			s.dock_home_tap(1400, 415, &mut b),
			Action::Show(Page::Dashboard)
		);
		assert!(s.notes.local);
	}
	#[test]
	fn text_limits_preserve_extensions() {
		let name =
			"Very long document with multiple revisions — подготовка к запуску 2026 final-v21.pdf";
		for width in [600, 1070, 1150, 1340] {
			let (a, b) = parts(name, width);
			assert!(b.ends_with(".pdf"));
			assert!(BODY.width(a, -1) + BODY.width("...", -1) + BODY.width(b, -1) <= width)
		}
	}
}
