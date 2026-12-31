//! Single geometry for e-ink rendering and pen hit testing.
use super::{
	canvas::Canvas,
	text::{self, BODY, LABEL},
	workspace::controls::frame,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
	Char(u8),
	Shift,
	Symbols,
	Back,
}
#[derive(Clone, Copy)]
struct Cap {
	x: i32,
	y: i32,
	w: i32,
	key: Key,
}
const H: i32 = 134;
fn caps(layout: usize, mut emit: impl FnMut(Cap)) {
	// Scale both endpoints of each key, including the half-width stagger.
	let pos = |x: i32| super::EDGE - 6 + (x - 90) * (super::INNER + 12) / 1440;
	let mut emit = |mut key: Cap| {
		let right = pos(key.x + key.w);
		key.x = pos(key.x);
		key.w = right - key.x;
		emit(key);
	};
	let rows: [&[u8]; 4] = match layout {
		1 => [b"1234567890", b"QWERTYUIOP", b"ASDFGHJKL", b"ZXCVBNM"],
		2 => [b"!@#$%^&*()", b"-_=+[]{}|~", b":;'\"<>?/\\", b"`.,0123"],
		_ => [b"1234567890", b"qwertyuiop", b"asdfghjkl", b"zxcvbnm"],
	};
	for (r, letters) in rows.iter().enumerate() {
		let left = 810 - letters.len() as i32 * 72;
		for (i, &ch) in letters.iter().enumerate() {
			emit(Cap {
				x: left + 144 * i as i32,
				y: 924 + 148 * r as i32,
				w: 144,
				key: Key::Char(ch),
			});
		}
	}
	emit(Cap {
		x: 90,
		y: 1368,
		w: 216,
		key: Key::Shift,
	});
	emit(Cap {
		x: 1314,
		y: 1368,
		w: 216,
		key: Key::Back,
	});
	for (x, w, key) in [
		(90, 288, Key::Symbols),
		(378, 144, Key::Char(b',')),
		(522, 576, Key::Char(b' ')),
		(1098, 144, Key::Char(b'.')),
		(1242, 288, Key::Char(b'-')),
	] {
		emit(Cap { x, y: 1516, w, key });
	}
}
pub fn hit(layout: usize, x: i32, y: i32) -> Option<Key> {
	let mut key = None;
	caps(layout, |c| {
		if (c.x..c.x + c.w).contains(&x) && (c.y..c.y + H).contains(&y) {
			key = Some(c.key)
		}
	});
	key
}
pub fn draw(canvas: &mut Canvas, layout: usize) {
	caps(layout, |c| {
		let buf;
		let (caption, font) = match c.key {
			Key::Char(b' ') => ("Space", &BODY),
			Key::Char(v) => {
				buf = [v];
				(core::str::from_utf8(&buf).unwrap_or(""), &BODY)
			}
			Key::Shift => (if layout == 2 { "ABC" } else { "Shift" }, &LABEL),
			Key::Back => ("Delete", &LABEL),
			Key::Symbols => (if layout == 2 { "abc" } else { "#+=" }, &BODY),
		};
		frame(canvas, c.x + 6, c.y + 3, c.w - 12, H - 6, 18);
		if (layout == 1 && c.key == Key::Shift) || (layout == 2 && c.key == Key::Symbols) {
			canvas.fill_rect(c.x + 20, c.y + 115, c.w - 40, 6, 255);
		}
		text::draw_centered(font, canvas, c.x + c.w / 2, c.y + 81, caption, 0, 255);
	});
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn outer_keys_follow_page_gutters() {
		for layout in 0..3 {
			let mut bounds = (1620, 0);
			caps(layout, |c| {
				bounds.0 = bounds.0.min(c.x + 6);
				bounds.1 = bounds.1.max(c.x + c.w - 6);
				assert_eq!(hit(layout, c.x + 6, c.y + 60), Some(c.key));
				assert_eq!(hit(layout, c.x + c.w - 7, c.y + 60), Some(c.key));
			});
			assert_eq!(bounds, (24, 1596));
		}
	}
	#[test]
	fn all_printable_ascii_reachable() {
		let mut found = [false; 128];
		for layout in 0..3 {
			caps(layout, |c| {
				assert_eq!(hit(layout, c.x + c.w / 2, c.y + 67), Some(c.key));
				if let Key::Char(v) = c.key {
					found[v as usize] = true;
				}
			});
		}
		for ch in 32u8..=126 {
			assert!(found[ch as usize], "missing {}", ch as char);
		}
	}
}
