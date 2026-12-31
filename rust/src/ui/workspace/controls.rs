use super::*;
pub(crate) fn stroke(c: &mut Canvas, a: (i32, i32), b: (i32, i32), weight: i32) {
	let dx = b.0 - a.0;
	let dy = b.1 - a.1;
	let steps = dx.abs().max(dy.abs()).max(1);
	for i in 0..=steps {
		c.fill_rect(
			a.0 + dx * i / steps,
			a.1 + dy * i / steps,
			weight,
			weight,
			255,
		)
	}
}
pub(crate) fn path(c: &mut Canvas, x: i32, y: i32, p: &[(i32, i32)], w: i32) {
	for edge in p.windows(2) {
		stroke(
			c,
			(x + edge[0].0, y + edge[0].1),
			(x + edge[1].0, y + edge[1].1),
			w,
		)
	}
}
use crate::ui::solid::*;
pub(crate) fn pen(c: &mut Canvas, x: i32, y: i32) {
	PEN.draw(c, x + 26, y + 26)
}
pub(crate) fn list(c: &mut Canvas, x: i32, y: i32) {
	LIST.draw(c, x + 23, y + 18)
}
pub(crate) fn search(c: &mut Canvas, x: i32, y: i32) {
	SEARCH.draw(c, x + 6, y + 6)
}
pub(crate) fn arrow(c: &mut Canvas, x: i32, y: i32) {
	BACK.draw(c, x + 23, y)
}

// Outlined controls use the same three-pixel line on paper and in previews.
pub(crate) fn frame(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: i32) {
	let r = r.min(w / 2).min(h / 2);
	if r < 3 {
		return;
	}
	c.fill_rect(x + r, y, w - 2 * r, 3, 255);
	c.fill_rect(x + r, y + h - 3, w - 2 * r, 3, 255);
	c.fill_rect(x, y + r, 3, h - 2 * r, 255);
	c.fill_rect(x + w - 3, y + r, 3, h - 2 * r, 255);
	for a in 0..r {
		for b in 0..r {
			let d = a * a + b * b;
			if ((r - 3) * (r - 3)..r * r).contains(&d) {
				for xx in [x + r - 1 - a, x + w - r + a] {
					for yy in [y + r - 1 - b, y + h - r + b] {
						c.ink(xx, yy, 255);
					}
				}
			}
		}
	}
}
pub(crate) fn check(c: &mut Canvas, x: i32, y: i32, on: bool) {
	frame(c, x, y, 44, 44, 10);
	if on {
		CHECK.draw(c, x + 22, y + 22);
	}
}
pub(crate) fn chevron(c: &mut Canvas, x: i32, y: i32) {
	RIGHT.draw(c, x + 8, y)
}
pub(crate) fn file(c: &mut Canvas, x: i32, y: i32, k: u32) {
	let icon = match k {
		1 => LARGEFOLDER,
		2 => LARGENOTE,
		_ => FILE,
	};
	icon.draw(c, x + 43, y + 46)
}
pub(crate) fn settings_icon(c: &mut Canvas, x: i32, y: i32, i: usize) {
	[
		CONTRAST, WIDGETS, WIFI, BLUETOOTH, DISPLAY, PEN, CLOCK, MOON, LOCK, INFO, CLOUD, BOOK,
		CALCULATOR, TIMER,
	][i]
		.draw(c, x + 26, y + 26);
}
pub(crate) fn glyph(c: &mut Canvas, x: i32, y: i32, index: usize) {
	let icon = [CLOUD, SYNC, FILTER, WIFI, STORAGE, LIST, HISTORY];
	icon.get(index).unwrap_or(&FOLDER).draw(c, x + 27, y + 24);
}
