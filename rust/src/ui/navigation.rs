use super::{
	canvas::Canvas,
	desk::{body, button, label},
	screens::Line,
	touch::Event,
};
use core::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom {
	pub scale: i32,
	pub x: i32,
	pub y: i32,
}
impl Zoom {
	pub const FIT: Self = Self {
		scale: 100,
		x: 0,
		y: 0,
	};
	pub fn change(self, e: Event) -> Self {
		let Event::Transform { from, to, ratio } = e else {
			return Self::FIT;
		};
		let scale = (self.scale * ratio / 100).clamp(100, 400);
		let axis = |old: i32, a: i32, b: i32, start: i32, size: i32| {
			(old + (a - start) * 100 / self.scale - (b - start) * 100 / scale)
				.clamp(0, size - (size * 100 + scale - 1) / scale)
		};
		Self {
			scale,
			x: axis(self.x, from.0, to.0, 90, 1440),
			y: axis(self.y, from.1, to.1, 180, 1800),
		}
	}
	pub fn draw(self, c: &mut Canvas, y: i32) {
		let mut text = Line::new();
		let _ = write!(text, "{}%", self.scale);
		button(c, 678, y, 264, text.as_str());
	}
	#[cfg(not(test))]
	pub fn project(self, buf: &mut [u8], base: Option<&mut [u8; 324000]>) {
		unsafe extern "C" {
			fn page_zoom(dst: *mut u8, base: *mut u8, scale: u32, x: u32, y: u32);
		}
		assert_eq!(buf.len(), 1620 * 2160);
		unsafe {
			page_zoom(
				buf.as_mut_ptr(),
				base.map_or(core::ptr::null_mut(), |p| p.as_mut_ptr()),
				self.scale as u32,
				self.x as u32,
				self.y as u32,
			);
		}
	}
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	Reader,
	Page(u32),
	Exit,
	File(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
	Save,
	Discard,
	Cancel,
}
pub fn choice(x: i32, y: i32) -> Option<Choice> {
	if !(170..1450).contains(&x) || !(835..1295).contains(&y) {
		return Some(Choice::Cancel);
	}
	if !(1090..1210).contains(&y) {
		return None;
	}
	match x {
		245..=574 => Some(Choice::Cancel),
		645..=974 => Some(Choice::Discard),
		1045..=1374 => Some(Choice::Save),
		_ => None,
	}
}
pub fn clear(c: &mut Canvas, y: usize, h: usize) {
	super::dialog::surface(c, 170, y as i32, 1280, h as i32);
}
pub fn confirm(c: &mut Canvas) {
	clear(c, 835, 460);
	c.fill_rect(245, 1058, 1130, 2, 255);
	body(c, 245, 945, "Save changes before leaving?");
	label(
		c,
		245,
		1020,
		"Discard undoes unsaved edits on this page only.",
	);
	for (x, name) in [(245, "Cancel"), (645, "Discard"), (1045, "Save")] {
		super::dialog::action(c, x, 1090, 330, name, x == 1045);
	}
}
pub fn seek(x: i32, pages: u32) -> u32 {
	(((x - 240).clamp(0, 1140) as u64 * pages.saturating_sub(1) as u64 + 570) / 1140) as u32
}
pub fn position(page: u32, pages: u32) -> i32 {
	240 + (1140 * page as u64 / pages.saturating_sub(1).max(1) as u64) as i32
}
pub fn browse(c: &mut Canvas, page: u32, pages: u32, mark: u32) {
	clear(c, 1660, 295);
	let mut s = Line::new();
	let _ = write!(s, "Page {} of {}", page + 1, pages);
	label(c, 240, 1750, s.as_str());
	label(c, 750, 1750, "Drag to jump   /   Dot to return");
	c.fill_rect(240, 1850, 1140, 5, 255);
	let x = position(page, pages) - 240;
	for dy in -20i32..=20 {
		let dx = (400 - dy * dy).isqrt();
		c.fill_rect(position(mark, pages) - dx, 1852 + dy, dx * 2 + 1, 1, 255);
	}
	c.fill_rect(220 + x, 1810, 40, 84, 255);
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn anchored_pinch_pan_and_limits() {
		let z = Zoom::FIT.change(Event::Transform {
			from: (810, 1080),
			to: (810, 1080),
			ratio: 200,
		});
		assert_eq!((z.scale, z.x, z.y), (200, 360, 450));
		let pan = z.change(Event::Transform {
			from: (800, 1080),
			to: (1000, 880),
			ratio: 100,
		});
		assert_eq!((pan.x, pan.y), (260, 550));
		assert_eq!(
			pan.change(Event::Transform {
				from: (0, 0),
				to: (80, 250),
				ratio: 25
			}),
			Zoom::FIT
		);
		assert_eq!((seek(0, 100), seek(810, 5), seek(1619, 5)), (0, 2, 4));
		assert_eq!(choice(100, 1130), Some(Choice::Cancel));
		assert_eq!(choice(303, 1130), Some(Choice::Cancel));
		assert_eq!(choice(800, 1130), Some(Choice::Discard));
		assert_eq!(choice(1100, 1130), Some(Choice::Save));
		assert_eq!(choice(800, 990), None);
	}
}
