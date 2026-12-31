use super::*;
use crate::ui::solid;

const PITCH: i32 = 128;
const RAIL_TOP: i32 = (2160 - 9 * PITCH - 40) / 2;
const RAIL_WIDTH: i32 = 434;
pub(super) fn icon(c: &mut Canvas, i: usize, x: i32, y: i32) {
	[solid::HOME, solid::LIBRARY, solid::CALENDAR, solid::APPS][i].draw(c, x + 26, y + 25)
}
impl Shell {
	pub fn docked(&self, page: Page, b: &Browser) -> bool {
		page == Page::Dashboard
			|| (page == Page::Home && b.plain())
			|| page == Page::Apps
			|| (page == Page::Day && self.editor.is_none())
	}
	pub fn open_rail(&mut self, page: Page, b: &Browser) -> bool {
		if self.modal() || b.showing() || b.menu_open() || !self.docked(page, b) {
			return false;
		}
		self.menu = Menu::Rail(page);
		true
	}
	pub(super) fn rail(&self, c: &mut Canvas, page: Page) {
		super::super::dialog::surface(c, crate::ui::EDGE, RAIL_TOP, RAIL_WIDTH, 9 * PITCH + 40);
		for i in 0..9 {
			let cy = RAIL_TOP + 20 + PITCH * i + PITCH / 2;
			let title = match i {
				0..=3 => {
					if page == SPACES[i as usize] {
						c.swatch(crate::ui::EDGE, cy - 50, 10, 100, 3);
					}
					icon(c, i as usize, 45, cy - 24);
					TABS[i as usize]
				}
				4 => {
					controls::pen(c, 45, cy - 26);
					"Note"
				}
				5 => {
					controls::list(c, 45, cy - 17);
					"Drafts"
				}
				6 => {
					solid::NEW.draw(c, 71, cy);
					"New"
				}
				7 if page == Page::Home => {
					solid::NOTE.draw(c, 71, cy);
					"Local notes"
				}
				7 => {
					controls::search(c, 65, cy);
					"Search"
				}
				_ => {
					solid::SETTINGS.draw(c, 71, cy);
					"Settings"
				}
			};
			if i == 4 || i == 8 {
				rule(c, 32, cy - PITCH / 2, RAIL_WIDTH - 64);
			}
			if i < 4 && page == SPACES[i as usize] {
				head(c, 136, cy + 14, title);
			} else {
				body(c, 136, cy + 14, title);
			}
		}
	}
	pub(super) fn rail_tap(&mut self, page: Page, x: i32, y: i32, b: &mut Browser) -> Action {
		self.menu = Menu::Closed;
		if !(crate::ui::EDGE..crate::ui::EDGE + RAIL_WIDTH).contains(&x)
			|| !(RAIL_TOP + 20..RAIL_TOP + 20 + 9 * PITCH).contains(&y)
		{
			return Action::Show(page);
		}
		match (y - RAIL_TOP - 20) / PITCH {
			i @ 0..=3 => {
				self.custom = None;
				self.native = page == SPACES[i as usize] && crate::ui::content::replaces(i as u8);
				return Action::Show(SPACES[i as usize]);
			}
			4 => return self.continue_draft(page),
			5 => self.draft_menu(),
			6 => self.menu = Menu::New,
			7 if page == Page::Home => self.show_notes(true),
			7 => {
				b.search();
				return Action::Show(Page::Home);
			}
			_ => return Action::Show(Page::Settings),
		}
		Action::Show(page)
	}
	// Scale the existing cached indexed thumbnail without changing pigment IDs.
	pub(crate) fn cover(&mut self, c: &mut Canvas, i: u32, x: i32, y: i32, k: usize) -> bool {
		let page = self.progress(i).0;
		#[cfg(not(test))]
		{
			unsafe extern "C" {
				fn cloud_thumbnail(i: u32, page: u32, dst: *mut u8) -> i32;
			}
			if unsafe { cloud_thumbnail(i, page, self.thumbnail.as_mut_ptr()) } != 1 {
				return false;
			}
		}
		#[cfg(test)]
		let _ = page;
		for (j, &v) in self.thumbnail[..18000].iter().enumerate() {
			if v != 0 {
				let a = (y as usize + j / 120 * k) * c.width + x as usize + j % 120 * k;
				for r in 0..k {
					let start = a + r * c.width;
					c.pixels[start..start + k].fill(v);
				}
			}
		}
		outline(c, x - 1, y - 1, (120 * k + 2) as i32, (150 * k + 2) as i32);
		true
	}
}
