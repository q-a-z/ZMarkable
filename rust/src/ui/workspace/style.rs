use super::*;
// A single geometry backs both pen and touch. The dialog is composed
// over a saved copy of the sheet and never enters its history.
pub(super) fn invert(c: &mut Canvas, x: usize, y: usize, w: usize, h: usize) {
	for row in c.pixels.chunks_exact_mut(c.width).skip(y).take(h) {
		for b in &mut row[x..x + w] {
			*b = match 255 - *b {
				241..=246 => 255,
				n => n,
			}
		}
	}
}
impl Shell {
	pub fn theme(&self) -> usize {
		if self.data[8] == 0 {
			5
		} else {
			self.data[4] as usize
		}
	}
	pub fn treatment(&self, c: &mut Canvas) {
		match self.theme() {
			5 => clear(c, 0, 154, 1620, 8),
			1 => {
				clear(c, 0, 154, 1620, 8);
				clear(c, 0, 318, 1620, 8);
			}
			2 => {
				for x in [8, 1607] {
					for y in (360..2100).step_by(56) {
						c.fill_rect(x, y, 5, 5, 255)
					}
				}
				outline(c, 53, 61, 1514, 86)
			}
			3 => {
				rule(c, crate::ui::EDGE, 147, crate::ui::INNER);
				rule(c, crate::ui::EDGE, 331, crate::ui::INNER);
				for x in [10, 1608] {
					c.fill_rect(x, 17, 2, 2110, 255)
				}
			}
			4 => {
				invert(c, 0, 0, 1620, 322);
				for x in (100..1530).step_by(32) {
					c.fill_rect(x, 329, 15, 7, 255)
				}
			}
			_ => {}
		}
	}
	pub(super) fn cells(&self, mut visit: impl FnMut(usize, usize, i32, i32, i32, i32)) {
		for (key, y, h) in [(settings::PEN, 1342, 99), (settings::SHADE, 1635, 92)] {
			for i in 0..9 {
				visit(
					key,
					i,
					402 + 116 * (i % 5) as i32,
					y + h * (i / 5) as i32,
					116,
					h,
				)
			}
		}
		for i in 0..3 {
			visit(settings::SIZE, i, 402 + 193 * i as i32, 1540, 193, 91);
		}
	}
	pub fn tool_swap(x: i32, y: i32) -> bool {
		(846..990).contains(&x) && (1250..1342).contains(&y)
	}
	pub fn tool_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
		let mut result = None;
		self.cells(|key, n, a, b, w, h| {
			if (a..a + w).contains(&x) && (b..b + h).contains(&y) {
				result = Some((key, n))
			}
		});
		result
	}
	pub fn tool_dismiss(x: i32, y: i32) -> bool {
		!(382..1002).contains(&x) || !(1250..1837).contains(&y) || (x >= 866 && y >= 1727)
	}
	pub fn tools(&self, c: &mut Canvas) {
		use settings::*;
		fly(c, 382, 1250, 620, 587, 493, true);
		label(c, 407, 1310, super::super::screens::tool_name());
		label(c, 672, 1310, ["Thin", "Medium", "Thick"][get(SIZE)]);
		label(c, 868, 1310, "Swap");
		rule(c, 405, 1337, 574);
		rule(c, 405, 1540, 574);
		rule(c, 405, 1633, 574);
		super::super::dialog::primary(c, 866, 1728, 127, "Done");
		self.cells(|key, n, x, y, w, h| {
			let active = get(key) == n;
			let mid = x + w / 2;
			let cy = y + h / 2;
			if key == PEN {
				nib(c, mid, cy, n);
				if active {
					invert(c, (mid - 41) as usize, (cy - 44) as usize, 82, 88)
				}
			} else if key == SIZE {
				c.fill_rect(mid - 50, cy - 4, 100, 3 + n as i32 * 5, 255);
				if active {
					outline(c, x + 12, y + 11, w - 24, h - 22)
				}
			} else {
				super::super::screens::ink_dot(c, mid, cy, n, active);
			}
		});
	}
	pub fn index(&self, c: &mut Canvas, l: Live) {
		head(c, crate::ui::EDGE, 446, "Settings");
		let mut theme = Line::new();
		let _ = write!(theme, "Theme: {}", THEMES[self.theme()]);
		for (i, (a, b)) in [
			("Appearance", theme.as_str()),
			("Home widgets", NAMES[self.data[5] as usize]),
			("Wi-Fi", desk::state(l.radio.wifi)),
			("Bluetooth", desk::state(l.radio.bt)),
			("Display & home", "Start page and refresh"),
			("Writing", "Tools and ink"),
			("Date & time", "Time zone and clock"),
			("Power & sleep", "Timer, cover and sleep screen"),
			("Remote access", "SSH over USB and Wi-Fi"),
			("About", "System and display"),
			("Cloud & Sync", "rmfakecloud and sync options"),
			("Reading", "Page taps and swipe direction"),
		]
		.into_iter()
		.enumerate()
		{
			let x = crate::ui::EDGE + (crate::ui::INNER + 40) / 2 * (i % 2) as i32;
			let y = 530 + 242 * (i / 2) as i32;
			let w = (crate::ui::INNER - 40) / 2;
			rule(c, x, y, w);
			controls::settings_icon(c, x + 6, y + 58, i);
			body(c, x + 90, y + 103, a);
			label(c, x + 6, y + 170, b);
			controls::chevron(c, x + w - 47, y + 83);
		}
	}
}
fn nib(c: &mut Canvas, x: i32, y: i32, tool: usize) {
	use crate::ui::solid::*;
	[
		BALLPOINT,
		FINELINER,
		MARKER,
		PENCIL,
		MECHANICAL,
		BRUSH,
		HIGHLIGHTER,
		CALLIGRAPHY,
		SHADER,
	][tool]
		.draw(c, x, y);
}
