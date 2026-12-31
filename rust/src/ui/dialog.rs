//! Opaque paper surfaces and actions. Hit geometry belongs to the calling
//! screen. Use no shadow or dimmed backdrop on the electrophoretic panel.
use super::{
	canvas::Canvas,
	text::{self, LABEL},
	workspace::controls,
};

pub fn surface(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
	let r = 32.min(w / 2).min(h / 2);
	for j in 0..h {
		let d = (r - j.min(h - 1 - j)).max(0);
		let inset = r - (r * r - d * d).isqrt();
		let k = (y + j) as usize * c.width;
		c.pixels[k + (x + inset) as usize..k + (x + w - inset) as usize].fill(0);
	}
	controls::frame(c, x, y, w, h, r);
}
pub fn field(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
	controls::frame(c, x, y, w, h, 18);
	c.fill_rect(x, y + 20, 6, h - 40, 255);
}
pub fn action(c: &mut Canvas, x: i32, y: i32, w: i32, s: &str, primary: bool) {
	let visible = (LABEL.width(s, -1) + 72).max(152).min(w - 8);
	let left = x + (w - visible) / 2;
	if !primary {
		controls::frame(c, left, y + 13, visible, 80, 22);
	}
	let stride = c.width;
	let span = |j: i32| {
		let d = (22 - j.min(79 - j)).max(0);
		let inset = 22 - (484 - d * d).isqrt();
		let k = (y + 13 + j) as usize * stride;
		k + (left + inset) as usize..k + (left + visible - inset) as usize
	};
	if primary {
		for j in 0..80 {
			c.pixels[span(j)].fill(0);
		}
	}
	if s == "X" {
		super::solid::CLOSE.draw(c, x + w / 2, y + 53);
	} else {
		text::draw_centered(&LABEL, c, x + w / 2, y + 65, s, -1, 255);
	}
	if primary {
		for j in 0..80 {
			for v in &mut c.pixels[span(j)] {
				*v = 255 - *v;
			}
		}
	}
}
pub fn primary(c: &mut Canvas, x: i32, y: i32, w: i32, s: &str) {
	action(c, x, y, w, s, true)
}
