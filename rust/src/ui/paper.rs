//! An immutable ID identifies paper in the local note directory. Append only.
//! Layouts are drawn procedurally in document units, independent of strokes.
use super::content::{count, kind, mask, name, pattern, spacing, wide};
use super::{
	HEIGHT, WIDTH,
	canvas::Canvas,
	dialog,
	ink::NoteView,
	text::{self, LABEL},
};
use core::fmt::Write;
// Regular stationery has no page edges. Anchor the phase to the document,
// including negative coordinates, so a pan cannot introduce a blank seam.
fn continuous(id: u8, v: NoteView, w: i32, h: i32, mini: bool, mut plot: impl FnMut(i32, i32)) {
	let delta = spacing(id) as i64 * 256;
	let step = v.step as i64;
	let axis = |origin: i64, len: i32| {
		let first = (72 * 256 - origin).rem_euclid(delta);
		(first..len as i64 * step)
			.step_by(delta as usize)
			.map(move |a| (a / step) as i32)
	};
	if kind(id) == 2 {
		let r = if mini {
			0
		} else {
			(512 / step).clamp(1, 4) as i32
		};
		for y in axis(v.y, h) {
			for x in axis(v.x, w) {
				for b in (y - r).max(0)..=(y + r).min(h - 1) {
					for a in (x - r).max(0)..=(x + r).min(w - 1) {
						plot(a, b)
					}
				}
			}
		}
		return;
	}
	let grid = kind(id) == 3;
	if grid || !wide(id) {
		for y in axis(v.y, h) {
			for x in 0..w {
				if mini || (v.x.div_euclid(step) + x as i64).rem_euclid(3) != 2 {
					plot(x, y)
				}
			}
		}
	}
	if grid || wide(id) {
		for x in axis(v.x, w) {
			for y in 0..h {
				if mini || (v.y.div_euclid(step) + y as i64).rem_euclid(3) != 2 {
					plot(x, y)
				}
			}
		}
	}
}
// Project only the visible repeats. A rotated template follows the same
// document coordinates as the pen, including at negative offsets.
fn raster(id: u8, v: NoteView, w: i32, h: i32, mini: bool, mut plot: impl FnMut(i32, i32)) {
	let step = v.step as i64;
	if kind(id) != 0 {
		return continuous(id, v, w, h, mini, plot);
	}
	let (tw, th) = (1620 * 256i64, 1976 * 256i64);
	for j in v.y.div_euclid(th)..=(v.y + (h as i64 - 1) * step).div_euclid(th) {
		for i in v.x.div_euclid(tw)..=(v.x + (w as i64 - 1) * step).div_euclid(tw) {
			let project = |x: i32, y: i32| {
				let (a, b) = if wide(id) { (1619 - y, x) } else { (x, y) };
				(
					((i * tw - v.x + a as i64 * 256).div_euclid(step)) as i32,
					((j * th - v.y + b as i64 * 256).div_euclid(step)) as i32,
				)
			};
			let mut point = |x, y| {
				if (0..w).contains(&x) && (0..h).contains(&y) {
					plot(x, y)
				}
			};
			pattern(id, |x, y, a, b| {
				let dot = x == a && y == b;
				let (x, y) = project(x, y);
				let (a, b) = project(a, b);
				if dot {
					let d = if mini {
						0
					} else {
						(512 / step).clamp(1, 4) as i32
					};
					for u in -d..=d {
						for k in -d..=d {
							point(x + u, y + k)
						}
					}
					return;
				}
				if x.min(a) >= w || x.max(a) < 0 || y.min(b) >= h || y.max(b) < 0 {
					return;
				}
				let dx = a - x;
				let dy = b - y;
				let n = dx.abs().max(dy.abs()).max(1);
				for k in 0..=n {
					if mini || k % 3 != 2 {
						point(x + dx * k / n, y + dy * k / n)
					}
				}
			});
		}
	}
}
const BYTES: usize = WIDTH * HEIGHT / 8;
#[cfg(test)]
type Bits = Vec<u8>;
#[cfg(not(test))]
type Bits = &'static mut [u8; BYTES];
pub struct Paper {
	pub id: u8,
	mask: Bits,
	bare: Bits,
}
impl Paper {
	pub const fn new(#[cfg(not(test))] masks: &'static mut [[u8; BYTES]; 2]) -> Self {
		#[cfg(test)]
		let mask = Vec::new();
		#[cfg(test)]
		let bare = Vec::new();
		#[cfg(not(test))]
		let [mask, bare] = masks;
		Self { id: 0, mask, bare }
	}
	pub fn prepare(&mut self, id: u8, v: NoteView) {
		self.id = if (id as usize) < count() { id } else { 0 };
		if self.id < 2 {
			return;
		}
		#[cfg(test)]
		{
			self.mask.resize(BYTES, 0);
			self.bare.resize(BYTES, 0)
		}
		self.mask.fill(0);
		raster(id, v, 1620, 1976, false, |x, y| {
			let i = (y as usize + 184) * WIDTH + x as usize;
			self.mask[i / 8] |= 1 << (i % 8);
		});
	}
	// Compose over pure ink. The bare bit distinguishes a printed black
	// pixel from a black pen stroke even though they look identical.
	pub fn compose(&mut self, g: &mut [u8]) {
		if self.id < 2 {
			return;
		}
		self.bare.copy_from_slice(&self.mask[..]);
		for (n, &m) in self.mask.iter().enumerate() {
			let mut bits = m;
			while bits != 0 {
				let k = bits.trailing_zeros() as usize;
				let i = n * 8 + k;
				if g[i] == 0 {
					g[i] = super::waveform::tag(1)
				} else {
					self.bare[n] &= !(1 << k)
				}
				bits &= bits - 1;
			}
		}
	}
	#[inline]
	pub fn logical(&self, i: usize, p: u8) -> u8 {
		if self.id >= 2 && self.bare[i / 8] & (1 << (i % 8)) != 0 {
			0
		} else {
			p
		}
	}
	#[inline]
	pub fn apply(&mut self, i: usize, p: u8) -> u8 {
		if self.id >= 2 {
			let bit = 1 << (i % 8);
			if self.mask[i / 8] & bit != 0 {
				if p == 0 {
					self.bare[i / 8] |= bit;
					return 1;
				}
				self.bare[i / 8] &= !bit;
			}
		}
		p
	}
}
pub struct Picker {
	pub open: bool,
	id: u8,
	cat: u8,
	land: bool,
	page: usize,
	pub failed: bool,
}
impl Picker {
	pub fn new(open: bool, id: u8) -> Self {
		let mut s = Self {
			open,
			id,
			cat: mask(id).trailing_zeros() as u8,
			land: wide(id),
			page: 0,
			failed: false,
		};
		let page = s.items().position(|k| k == id).unwrap_or(0) / 9;
		s.page = page;
		s
	}
	fn items(&self) -> impl Iterator<Item = u8> + '_ {
		(0..count() as u8).filter(|&i| wide(i) == self.land && mask(i) & (1 << self.cat) != 0)
	}
	pub fn draw(&self, c: &mut Canvas) {
		use super::workspace::controls::frame;
		let (x, y, w, h) = super::layout::View::gallery();
		let right = x + w;
		let bottom = y + h;
		let label =
			|c: &mut Canvas, x, y, s: &str| text::draw_centered(&LABEL, c, x, y, s, -1, 255);
		dialog::surface(c, x, y, w, h);
		text::BOLD.draw(c, x + 46, y + 85, "Templates", -1, 255);
		for (i, s) in ["Portrait", "Landscape"].iter().enumerate() {
			let cx = right - 487 + 240 * i as i32;
			label(c, cx + 22, y + 76, s);
			let (a, b) = if i == 0 { (24, 34) } else { (34, 24) };
			let u = cx - LABEL.width(s, -1) / 2 - 12;
			frame(c, u - a / 2, y + 63 - b / 2, a, b, 4);
			if self.land == (i == 1) {
				c.fill_rect(u - a / 2 + 6, y + 63 - b / 2 + 6, a - 12, b - 12, 255)
			}
		}
		super::solid::CLOSE.draw(c, right - 66, y + 64);
		let inner = w - 72;
		c.fill_rect(x + 36, y + 209, inner, 2, 255);
		for (i, s) in ["Creative", "Lines", "Grids", "Planners"]
			.iter()
			.enumerate()
		{
			let cx = x + 36 + (2 * i as i32 + 1) * inner / 8;
			label(c, cx, y + 177, s);
			if i == self.cat as usize {
				c.fill_rect(cx - 85, y + 201, 170, 9, 255);
				c.swatch(cx - 85, y + 202, 170, 5, 4);
			}
		}
		let row = (h - 342) / 3;
		for (j, id) in self.items().skip(self.page * 9).take(9).enumerate() {
			let cx = x + 36 + (2 * (j as i32 % 3) + 1) * inner / 6;
			let top = y + 236 + j as i32 / 3 * row;
			let ph = (row - 102).min(296);
			let (pw, ph) = if self.land {
				(ph * 1976 / 1620, ph)
			} else {
				(ph * 1620 / 1976, ph)
			};
			let pw = pw.min(inner / 3 - 64);
			let ph = if self.land { pw * 1620 / 1976 } else { ph };
			let left = cx - pw / 2;
			let t = top + (row - 94 - ph) / 2;
			frame(c, left - 6, t - 6, pw + 12, ph + 12, 6);
			let (a, b) = if self.land { (ph, pw) } else { (pw, ph) };
			raster(
				id,
				NoteView {
					step: (1976 * 256 / b) as _,
					..NoteView::ORIGIN
				},
				a,
				b,
				true,
				|u, v| {
					let (u, v) = if self.land { (v, ph - 1 - u) } else { (u, v) };
					c.ink(left + u, t + v, 255);
				},
			);
			let s = name(id);
			let tracking =
				(-1).min((inner / 3 - 22 - LABEL.width(s, 0)) / (s.len() as i32 - 1).max(1));
			text::draw_centered(&LABEL, c, cx, top + row - 38, s, tracking, 255);
			if id == self.id {
				frame(c, left - 12, t - 12, pw + 24, ph + 24, 10);
				let a = left + pw - 23;
				c.fill_rect(a, t - 14, 42, 42, 255);
				for k in 0..=23 {
					let dy = if k < 8 { k } else { 16 - k };
					super::workspace::clear(c, (a + 8 + k) as usize, (t + 4 + dy) as usize, 4, 5);
				}
			}
		}
		c.fill_rect(x + 36, bottom - 110, inner, 2, 255);
		if self.page > 0 {
			super::solid::LEFT.draw(c, x + 57, bottom - 57);
			label(c, x + 164, bottom - 46, "Previous");
		}
		let pages = self.items().count().div_ceil(9).max(1);
		if self.page + 1 < pages {
			super::solid::RIGHT.draw(c, right - 59, bottom - 57);
			label(c, right - 135, bottom - 46, "Next");
		}
		let mut line = super::screens::Line::new();
		let _ = write!(line, "{} / {}", self.page + 1, pages);
		label(
			c,
			x + w / 2,
			bottom - 46,
			if self.failed {
				"Could not save template"
			} else {
				line.as_str()
			},
		);
	}
	pub fn tap(&mut self, x: i32, y: i32) -> Option<u8> {
		self.failed = false;
		let (ox, oy, w, h) = super::layout::View::gallery();
		let (x, y) = (x - ox, y - oy);
		let row = (h - 342) / 3;
		if !(0..w).contains(&x) || !(0..h).contains(&y) || (x >= w - 124 && y < 117) {
			self.open = false;
		} else if y < 117 && (w - 607..w - 127).contains(&x) {
			self.land = x >= w - 367;
			self.page = 0
		} else if (117..218).contains(&y) && (36..w - 36).contains(&x) {
			self.cat = ((x - 36) * 4 / (w - 72)) as u8;
			self.page = 0
		} else if (236..236 + row * 3).contains(&y) && (36..w - 36).contains(&x) {
			let j = (y - 236) / row * 3 + (x - 36) * 3 / (w - 72);
			return self.items().nth(self.page * 9 + j as usize);
		} else if y >= h - 106 {
			if x < 274 {
				self.page = self.page.saturating_sub(1)
			}
			if x >= w - 274 && self.items().count() > (self.page + 1) * 9 {
				self.page += 1
			}
		}
		None
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn catalog_coverage() {
		// Check the composed native raster, including the reserved Note header.
		let mut paper = Paper::new();
		let mut pixels = vec![0; WIDTH * HEIGHT];
		for id in 2..count() as u8 {
			pixels.fill(0);
			paper.prepare(id, NoteView::ORIGIN);
			paper.compose(&mut pixels);
			assert!(pixels[..WIDTH * 184].iter().all(|&p| p == 0));
			let mut quadrants = 0u8;
			for (y, row) in pixels[WIDTH * 184..].chunks_exact(WIDTH).enumerate() {
				// Dots centered on the division extend two pixels across it.
				if y.abs_diff(988) <= 3 {
					continue;
				}
				for (x, half) in row.chunks_exact(WIDTH / 2).enumerate() {
					let half = &half[4..half.len() - 4];
					if half.contains(&super::super::waveform::tag(1)) {
						quadrants |= 1 << (x + 2 * usize::from(y >= 988))
					}
				}
			}
			let expected = match id {
				18 => 14, // Landscape storyboard with notes to the right
				5 | 7 | 11 => 5,
				6 | 10 | 14 => 10,
				29 | 35 | 45 => 12,
				30 | 44 | 47 => 3,
				_ => 15,
			};
			assert_eq!(quadrants, expected, "{} {id}", name(id));
		}
	}
	#[test]
	fn gallery_paths() {
		let mut seen = vec![false; count()];
		for land in [false, true] {
			for cat in 0..4 {
				let mut p = Picker::new(true, 0);
				let (x, y, w, h) = super::super::layout::View::gallery();
				p.tap(x + w - if land { 247 } else { 487 }, y + 62);
				p.tap(x + 36 + (2 * cat + 1) * (w - 72) / 8, y + 164);
				for i in 0..p.items().count() {
					if i > 0 && i % 9 == 0 {
						p.tap(x + w - 120, y + h - 55);
					}
					let id = p
						.tap(
							x + 36 + (2 * (i % 3) as i32 + 1) * (w - 72) / 6,
							y + 330 + (i % 9 / 3) as i32 * ((h - 342) / 3),
						)
						.unwrap();
					assert_eq!(land, wide(id));
					assert_ne!(mask(id) & (1 << cat), 0);
					seen[id as usize] = true;
					let mut count = 0;
					raster(id, NoteView::ORIGIN, 1620, 1976, false, |_, _| count += 1);
					assert_eq!(count == 0, id < 2);
				}
			}
		}
		assert!(seen.iter().all(|v| *v));
	}
	#[test]
	fn ink_independent_of_print() {
		let mut p = Paper::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		p.prepare(49, NoteView::ORIGIN);
		p.compose(&mut g);
		let i = g.iter().position(|v| *v != 0).unwrap();
		assert!(i >= WIDTH * 184);
		assert_eq!(p.logical(i, 1), 0);
		assert_eq!(p.apply(i, 1), 1);
		assert_eq!(p.logical(i, 1), 1);
		assert_eq!(p.apply(i, 0), 1);
		assert_eq!(p.logical(i, 1), 0);
		g.fill(0);
		g[i] = super::super::waveform::tag(6);
		p.compose(&mut g);
		assert_eq!(p.logical(i, 6), 6);
		let mask = p.mask.clone();
		p.prepare(
			49,
			NoteView {
				x: -81 * 20 * 256,
				y: -81 * 24 * 256,
				..NoteView::ORIGIN
			},
		);
		assert!(mask == p.mask);
		p.prepare(
			49,
			NoteView {
				x: 256,
				y: 256,
				..NoteView::ORIGIN
			},
		);
		assert_eq!(p.apply(i - WIDTH + 2, 0), 1);
		p.prepare(
			49,
			NoteView {
				step: 128,
				..NoteView::ORIGIN
			},
		);
		assert_eq!(p.apply((i - 184 * WIDTH) * 2 + 184 * WIDTH, 0), 1);
	}
	#[test]
	fn gallery_images() {
		let Ok(dir) = std::env::var("ZM_RENDER") else {
			return;
		};
		for id in [0, 27, 42, 24, 71, 76] {
			let mut g = vec![0; WIDTH * HEIGHT];
			let mut c = Canvas::new(&mut g, WIDTH, HEIGHT);
			super::super::screens::writing_header(&mut c, 0, false);
			super::super::screens::note_action(&mut c, false);
			super::super::screens::canvas_scale(&mut c, 256);
			super::super::layout::View::Note.draw(&mut c, &mut vec![0; WIDTH * HEIGHT]);
			Picker::new(true, id).draw(&mut c);
			let mut bytes = b"P5\n1620 2160\n255\n".to_vec();
			bytes.extend(g.iter().map(|v| 255 - v));
			std::fs::write(format!("{dir}/paper{id}.pgm"), bytes).unwrap();
		}
	}
}
