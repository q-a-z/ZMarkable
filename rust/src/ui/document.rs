// Included by library.rs. Page requests always use the viewer worker.
use super::{
	navigation::{self, Target, Zoom},
	touch::Event as Gesture,
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
	None,
	Browse,
	Drawer,
	Confirm,
	Tools,
}
impl Browser {
	pub fn ready_to_write(&mut self) -> bool {
		if self.resume && self.annotatable {
			self.resume = false;
			true
		} else {
			false
		}
	}
	pub fn navigate(&mut self, target: Target, writing: bool) {
		self.overlay = Overlay::None;
		self.resume = false;
		match target {
			Target::Reader => self.reader_menu = false,
			Target::Page(p) => {
				if let Some((i, _)) = self.viewer {
					self.open(i, p);
					self.resume = writing;
				}
			}
			Target::Exit => {
				self.viewer = None;
				self.annotatable = false;
				self.zoom = Zoom::FIT;
			}
			Target::File(i) => self.open(i, 0),
		}
	}
	fn remember(&mut self, id: u32) {
		let n = self
			.recent
			.iter()
			.position(|v| *v == id)
			.unwrap_or(self.recent.len() - 1);
		self.recent[..=n].rotate_right(1);
		self.recent[0] = id;
	}
	fn drawer(&mut self) {
		self.drawer_len = 0;
		self.drawer_at = 0;
		let count = cloud::state()[4].clamp(0, 512) as u32;
		for id in self.recent.into_iter().chain(0..count) {
			if id >= count || self.drawer_ids[..self.drawer_len].contains(&(id as u16)) {
				continue;
			}
			let f = cloud::row(id as usize).1;
			if f < 0
				|| f & 32 != 0
				|| cloud::kind(id as usize) == 1
				|| (!self.recent.contains(&id) && f & 1 == 0)
			{
				continue;
			}
			self.drawer_ids[self.drawer_len] = id as u16;
			self.drawer_len += 1;
		}
		self.overlay = Overlay::Drawer;
	}
	pub fn render_overlay(&self, c: &mut Canvas) {
		match self.overlay {
			Overlay::Drawer => {
				navigation::clear(c, 175, 1250);
				body(c, 235, 285, "Recent and favorite files");
				button(c, 1220, 205, 160, "X");
				for (n, id) in self.drawer_ids[self.drawer_at..self.drawer_len]
					.iter()
					.take(6)
					.enumerate()
				{
					let y = 365 + n as i32 * 145;
					let (raw, flags) = cloud::row(*id as usize);
					body(c, 240, y + 64, shortened(&raw, 920));
					if flags & 1 != 0 {
						label(c, 1180, y + 62, "Starred");
					}
					c.fill_rect(240, y + 114, 1130, 2, 255);
				}
				if self.drawer_len == 0 {
					body(c, 235, 500, "No recent or favorite files");
				}
				let mut s = Line::new();
				let _ = write!(
					s,
					"{} / {}",
					self.drawer_at / 6 + 1,
					self.drawer_len.max(1).div_ceil(6)
				);
				label(c, 240, 1350, s.as_str());
				label(c, 840, 1350, "Swipe left or right to browse");
			}
			Overlay::Browse => {
				if let Some((_, page)) = self.viewer {
					navigation::browse(
						c,
						self.preview.unwrap_or(page),
						self.pages,
						self.bookmark.unwrap_or(self.origin),
					)
				}
			}
			Overlay::Confirm => navigation::confirm(c),
			Overlay::None | Overlay::Tools => {}
		}
	}
	pub fn preview_page(&mut self, x: i32) -> bool {
		let Some((i, p)) = self.viewer else {
			return false;
		};
		let next = navigation::seek(x, self.pages);
		if p == next {
			return false;
		}
		self.open(i, next);
		true
	}
	pub fn overlay_event(&mut self, e: Gesture) -> Option<Target> {
		match self.overlay {
			Overlay::Drawer => match e {
				Gesture::Left => {
					if self.drawer_at + 6 < self.drawer_len {
						self.drawer_at += 6;
					}
				}
				Gesture::Right => self.drawer_at = self.drawer_at.saturating_sub(6),
				Gesture::Tap(x, y) => {
					self.overlay = Overlay::None;
					if (200..1420).contains(&x) && (365..1235).contains(&y) {
						let i = self.drawer_at + (y - 365) as usize / 145;
						if i < self.drawer_len {
							return Some(Target::File(self.drawer_ids[i] as u32));
						}
					}
				}
				Gesture::Up | Gesture::Close => self.overlay = Overlay::None,
				_ => {}
			},
			Overlay::Browse => {
				if let Gesture::Preview(x) = e {
					self.preview = Some(navigation::seek(x, self.pages));
					return None;
				}
				self.overlay = Overlay::None;
				self.preview = None;
				if let Some((_, page)) = self.viewer {
					let next = match e {
						Gesture::Seek(x) | Gesture::Tap(x, 1750..=1955) => {
							let mark = self.bookmark.unwrap_or(self.origin);
							let n = if (x - navigation::position(mark, self.pages)).abs() < 28 {
								mark
							} else {
								navigation::seek(x, self.pages)
							};
							if n != self.origin {
								self.bookmark = Some(self.origin);
							}
							n
						}
						_ => self.origin,
					};
					if next != page {
						return Some(Target::Page(next));
					}
				}
			}
			_ => {}
		}
		None
	}
	pub fn reader_gesture(&mut self, e: Gesture) -> Option<Target> {
		let e = if super::settings::get(super::settings::SWIPE) == 1 {
			match e {
				Gesture::Left => Gesture::Right,
				Gesture::Right => Gesture::Left,
				_ => e,
			}
		} else {
			e
		};
		let map = |(x, y): (i32, i32)| (90 + x * 8 / 9, 180 + (y - 67) * 8 / 9);
		self.gesture(match e {
			Gesture::Transform { from, to, ratio } => Gesture::Transform {
				from: map(from),
				to: map(to),
				ratio,
			},
			_ => e,
		})
	}
	pub fn gesture(&mut self, e: Gesture) -> Option<Target> {
		if e == Gesture::Drawer {
			self.drawer();
			return None;
		}
		let (_, p) = self.viewer?;
		match e {
			Gesture::Close => return Some(Target::Exit),
			Gesture::Left if p + 1 < self.pages => return Some(Target::Page(p + 1)),
			Gesture::Right if p > 0 => return Some(Target::Page(p - 1)),
			Gesture::Browse if self.pages > 1 => {
				self.origin = p;
				self.preview = None;
				self.overlay = Overlay::Browse;
			}
			Gesture::Transform { .. } if self.pages > 0 => self.zoom = self.zoom.change(e),
			_ => {}
		}
		None
	}
	pub fn list_gesture(&mut self, e: Gesture) {
		if self.mode != Mode::List {
			return;
		}
		match e {
			Gesture::Right if self.folder != ROOT => {
				self.tap(130, 405);
			}
			Gesture::Left | Gesture::Up | Gesture::Browse => {
				self.tap(1300, 1620);
			}
			Gesture::Right | Gesture::Down | Gesture::Close => {
				self.tap(180, 1620);
			}
			Gesture::Hold(x, y) if !self.selecting => {
				for j in 0..PAGE {
					let (xx, yy, w, h) = self.row_pos(j);
					if self.top + j < self.len
						&& (xx..xx + w).contains(&x)
						&& (yy..yy + h).contains(&y)
					{
						self.popup = Some((j, self.ids[self.top + j] as u32));
						break;
					}
				}
			}
			_ => {}
		}
	}
}

#[cfg(test)]
mod navigation_tests {
	use super::*;
	#[test]
	fn return_from_annotate_keeps_page_and_zoom() {
        let mut b = Browser::new();
        b.open(5, 2);
        b.reader_menu = true;
        b.annotatable = true;
        b.resume = true;
        b.zoom.scale = 180;
        b.navigate(Target::Reader, true);
        assert_eq!(b.viewer,Some((5,2)));
        assert_eq!(b.zoom.scale,180);
        assert!(!b.reader_menu && !b.ready_to_write());
    }
    #[test]
    fn page_change_only_on_commit() {
		let mut b = Browser::new();
		b.open(5, 0);
		b.pages = 3;
		assert_eq!(b.gesture(Gesture::Right), None);
		let next = b.gesture(Gesture::Left).unwrap();
		assert_eq!(b.viewer, Some((5, 0)));
		b.navigate(next, true);
		assert_eq!(b.viewer, Some((5, 1)));
		assert!(!b.ready_to_write());
		b.annotatable = true;
		assert!(b.ready_to_write());
		assert!(!b.ready_to_write());
		b.gesture(Gesture::Browse);
		let to = b.overlay_event(Gesture::Seek(1400)).unwrap();
		b.navigate(to, false);
		assert_eq!(b.viewer, Some((5, 2)));
		assert_eq!(b.gesture(Gesture::Left), None);
		b.gesture(Gesture::Browse);
		assert!(b.preview_page(240));
		assert_eq!(
			b.overlay_event(Gesture::Tap(800, 500)),
			Some(Target::Page(2))
		);
		b.navigate(Target::Page(2), false);
		b.gesture(Gesture::Browse);
		assert_eq!(b.overlay_event(Gesture::Seek(810)), Some(Target::Page(1)));
	}
}
