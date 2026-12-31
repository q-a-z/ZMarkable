//! Trusted picker. Candidates only render into preview pixels, never into
//! input routing or the active layout until the workspace commit succeeds.
use super::*;
use crate::ui::{WIDTH, content, dialog, layout::View, screens, status};
const PREF: core::ops::Range<usize> = 192..212; // reserved ZUI1 space before planner tasks
impl Shell {
	pub fn restore_package(&self) {
		content::select(&self.data[PREF]);
	}
	pub fn close_packages(&mut self) {
		self.menu = Menu::Closed;
	}
	pub fn choosing_package(&self) -> bool {
		matches!(self.menu, Menu::Packages(_))
	}
	pub fn package_link(&self, c: &mut Canvas) {
		button(c, 1060, 362, 470, "UI packages");
	}
	pub fn package_button(x: i32, y: i32) -> bool {
		(1060..1530).contains(&x) && (362..468).contains(&y)
	}
	pub(super) fn open_packages(&mut self) {
		self.package_error = false;
		self.menu = Menu::Packages(content::pending().unwrap_or(content::active()));
	}
	pub(super) fn package_tap(&mut self, i: usize, x: i32, y: i32) {
		let n = content::catalog().packages().count();
		if (96..246).contains(&y) && x < 396 {
			self.menu = Menu::Closed;
			return;
		}
		if (336..488).contains(&y) {
			let j = if x < 150 {
				if i < 3 {
					return;
				}
				i / 3 * 3 - 3
			} else if x >= 1470 {
				i / 3 * 3 + 3
			} else {
				i / 3 * 3 + ((x - 150) / 440) as usize
			};
			if j < n {
				self.menu = Menu::Packages(j)
			}
			return;
		}
		if !(1880..2020).contains(&y) {
			return;
		}
		if (80..480).contains(&x) {
			self.menu = Menu::Closed;
			return;
		}
		if content::pending() == Some(i) {
			let apply = (1040..1540).contains(&x);
			if !apply && !(520..1000).contains(&x) {
				return;
			}
			if content::resolve(apply) {
				super::super::layout::activate();
				self.menu = Menu::Closed;
			} else {
				self.package_error = true;
			}
			return;
		}
		if !(1040..1540).contains(&x)
			|| self.failed
			|| i == content::active()
			|| content::pending().is_some()
		{
			return;
		}
		if let Some(p) = content::catalog().packages().nth(i) {
			let mut old = [0u8; 20];
			old.copy_from_slice(&self.data[PREF]);
			self.data[PREF].copy_from_slice(&p.id);
			self.save();
			if self.failed {
				self.data[PREF].copy_from_slice(&old);
				return;
			}
			self.custom = None;
			self.native = false;
			self.restore_package();
			self.menu = Menu::Closed;
		}
	}
	pub fn package_preview(
		&self,
		c: &mut Canvas,
		scratch: &mut [u8],
		live: Live,
		battery: Option<u8>,
	) {
		let Menu::Packages(i) = self.menu else { return };
		// Draw the same Settings controls, note header and toolbar as on device.
		let candidate = if content::pending() == Some(i) {
			8 + i
		} else {
			i
		};
		c.clear();
		self.index(c, live);
		View::Settings.project(c, scratch, 0, 0, candidate);
		c.pixels
			.copy_within(530 * WIDTH..1256 * WIDTH, 1070 * WIDTH);
		c.pixels[..1070 * WIDTH].fill(0);
		c.pixels[1796 * WIDTH..].fill(0);
		let note = &mut Canvas::new(&mut c.pixels[558 * WIDTH..], WIDTH, 184);
		screens::writing_header(note, 0, false);
		screens::note_action(note, false);
		screens::canvas_scale(note, 256);
		View::Note.project(note, scratch, 0, 0, candidate);
		let (w, h) = (screens::SIDE_W, screens::SIDE_H);
		let bar = &mut Canvas::new(&mut c.pixels[792 * WIDTH..], w, h);
		screens::Side::paint_bar(bar.pixels, false);
		View::Toolbar.project(bar, scratch, 0, 0, candidate);
		scratch[..w * h].copy_from_slice(bar.pixels);
		bar.clear();
		for j in 0..h {
			let a = (792 + j) * WIDTH + (WIDTH - w) / 2;
			c.pixels[a..a + w].copy_from_slice(&scratch[j * w..(j + 1) * w]);
		}
		status::draw(c, live, battery);
		controls::arrow(c, crate::ui::EDGE + 2, 165);
		label(c, crate::ui::EDGE + 60, 179, "Settings");
		head(c, crate::ui::EDGE, 305, "UI packages");
		let mut line = Line::new();
		let _ = write!(
			line,
			"Active: {}",
			content::catalog()
				.packages()
				.nth(content::active())
				.unwrap()
				.name
		);
		text::draw_centered(&LABEL, c, 1240, 296, line.as_str(), -1, 255);
		let n = content::catalog().packages().count();
		if i >= 3 {
			controls::arrow(c, 70, 410)
		}
		if i / 3 * 3 + 3 < n {
			controls::chevron(c, 1520, 410)
		}
		for (j, p) in content::catalog()
			.packages()
			.enumerate()
			.skip(i / 3 * 3)
			.take(3)
		{
			let x = 150 + (j % 3) as i32 * 440;
			dialog::action(c, x, 355, 440, p.name, i == j);
		}
		rule(c, crate::ui::EDGE, 495, crate::ui::INNER);
		label(c, crate::ui::EDGE, 557, "NOTE PREVIEW");
		label(c, crate::ui::EDGE, 1016, "SETTINGS PREVIEW");
		rule(c, crate::ui::EDGE, 1796, crate::ui::INNER);
		button(c, 80, 1897, 400, "Cancel");
		if let Some(j) = content::pending() {
			if j == i {
				label(c, crate::ui::EDGE, 1856, "Update preview");
				button(c, 520, 1897, 480, "Discard update");
				dialog::primary(c, 1040, 1897, 500, "Apply update");
			} else {
				label(c, 535, 1964, "Review the pending update first");
			}
			if self.package_error {
				label(
					c,
					crate::ui::EDGE,
					2090,
					"Storage error. Check the package before retrying.",
				)
			}
		} else if self.failed {
			label(
				c,
				crate::ui::EDGE,
				2090,
				"Storage unavailable. Layout unchanged.",
			)
		} else if i != content::active() {
			dialog::primary(c, 1040, 1897, 500, "Apply")
		} else {
			label(c, 1230, 1964, "Active")
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn unavailable_workspace_does_not_change_package() {
		let mut shell = Shell::new();
		shell.load();
		shell.restore_package();
		shell.failed = true;
		let before = shell.data;
		shell.open_packages();
		shell.package_tap(0, 810, 410);
		shell.package_tap(1, 1300, 1950);
		assert_eq!(shell.data, before);
		assert_eq!(content::active(), 0);
		assert!(shell.choosing_package());
	}
	#[test]
	fn missing_layout_falls_back_without_erasing_preferences() {
		let mut shell = Shell::new();
		shell.load();
		shell.data[PREF].fill(b'x');
		shell.restore_package();
		assert_eq!(content::active(), 0);
		assert_eq!(shell.data[PREF], [b'x'; 20]);
	}
}
