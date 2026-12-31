// The shelf owns layout only. File operations still pass through the checked
// Browser handlers, including the confirmation for local trash.
use super::workspace::{Shell, fly};
use super::{EDGE, INNER};
const TYPES: [&str; 6] = ["All", "Notes", "Books", "PDF", "Favorites", "Trash"];
const TAGS: [&str; 5] = ["No tag", "Work", "Study", "Personal", "Creative"];
#[derive(Copy, Clone)]
enum Choices {
	Sort,
	Tags,
	Assign(u32),
}
// The shelf uses LABEL with one pixel of tracking. Reserve the suffix before
// measuring the prefix, including the byte limit of the stack buffer.
fn shelf_name(raw: &[u8], width: i32) -> Line {
	let s = shortened(raw, i32::MAX);
	let mut out = Line::new();
	if s.len() <= 64 && LABEL.width(s, 1) <= width {
		let _ = out.write_str(s);
		return out;
	}
	let ext = match s.rfind('.') {
		Some(i)
			if matches!(s[i..].len(), 2..=6)
				&& s[i + 1..].bytes().all(|v| v.is_ascii_alphanumeric()) =>
		{
			&s[i..]
		}
		_ => "",
	};
	let mut suffix = Line::new();
	let _ = write!(suffix, "...{ext}");
	let tail = suffix.as_str();
	let room = width - LABEL.width(tail, 1) - 1;
	for ch in s[..s.len() - ext.len()].chars() {
		if out.as_str().len() + ch.len_utf8() + tail.len() > 64
			|| LABEL.width(out.as_str(), 1) + 1 + LABEL.width(ch.encode_utf8(&mut [0; 4]), 1) > room
		{
			break;
		}
		let _ = out.write_char(ch);
	}
	let _ = out.write_str(tail);
	out
}
impl Browser {
	pub(crate) fn plain(&self) -> bool {
		self.mode == Mode::List && !self.selecting
	}
	pub fn menu_open(&self) -> bool {
		self.copying() || self.popup.is_some() || self.choices.is_some()
	}
	pub fn dismiss(&mut self) {
		self.popup = None;
		self.choices = None
	}
	fn row_pos(&self, j: usize) -> (i32, i32, i32, i32) {
		if !self.grid {
			return (EDGE, 380 + j as i32 * 244, INNER, 242);
		}
		if j < self.folder_count {
			return (
				EDGE + (j % 2) as i32 * ((INNER + 36) / 2),
				380 + (j / 2) as i32 * 143,
				(INNER - 36) / 2,
				123,
			);
		}
		let rows = self.folder_count.div_ceil(2) as i32;
		let n = j - self.folder_count;
		let h = if self.folder_count >= 3 {
			900
		} else {
			(1460 - 143 * rows) / 2
		};
		(
			EDGE + ((INNER + 36) / 3) * (n % 3) as i32,
			380 + 143 * rows + h * (n / 3) as i32,
			(INNER - 72) / 3,
			h,
		)
	}
	fn menu_rect(&self, j: usize) -> (i32, i32, i32, bool) {
		let (x, mut y, w, h) = self.row_pos(j);
		if self.grid && j >= self.folder_count {
			y += h - 145;
		}
		let anchor = x + w - 70;
		let above = y > 1120;
		(
			(anchor - 528).clamp(EDGE, 1620 - EDGE - 608),
			if above { y - 708 } else { y + 135 },
			anchor,
			above,
		)
	}
	pub(super) fn home_collection(&mut self, category: usize) {
		self.dismiss();
		self.mode = Mode::List;
		self.selecting = false;
		self.top = 0;
		self.qlen = 0;
		self.tag = 0;
		self.folder = ROOT;
		self.category = category;
		self.filter = match category {
			4 => Filter::Starred,
			2 => Filter::All,
			_ => Filter::Folder,
		};
	}
	pub fn shelf(&mut self, c: &mut Canvas, model: &mut Shell) {
		if !self.plain() {
			self.draw(c);
			if self.mode == Mode::Search {
				button(
					c,
					865,
					379,
					660,
					if self.everywhere {
						"Scope: Everywhere"
					} else {
						"Scope: This folder"
					},
				);
			}
			return;
		}
		self.grid = model.grid();
		self.refresh();
		let mut n = 0;
		for j in 0..self.len {
			let i = self.ids[j];
			let k = cloud::kind(i.into());
			if match self.category {
				1 => k != 2,
				2 => !matches!(k, 3..=11),
				3 => k != 3,
				_ => false,
			} {
				continue;
			}
			if self.tag != 0 && model.tag(i.into()) != self.tag {
				continue;
			}
			self.ids[n] = i;
			n += 1;
		}
		self.len = n;
		self.top = self.top.min(n.saturating_sub(1) / PAGE * PAGE);
		self.folder_count = self.ids[self.top..self.len]
			.iter()
			.take(PAGE)
			.take_while(|&&i| cloud::kind(i.into()) == 1)
			.count();
		super::workspace::controls::frame(c, EDGE, 106, INNER, 88, 20);
		super::workspace::controls::search(c, 71, 144);
		let folder = cloud::row(self.folder as usize).0;
		body(
			c,
			125,
			164,
			if self.qlen > 0 {
				shortened(&self.query[..self.qlen], 808)
			} else if self.folder != ROOT {
				shortened(&folder, 810)
			} else {
				"Search library"
			},
		);
		label(c, 1460, 161, if self.grid { "List" } else { "Grid" });
		c.fill_rect(1390, 119, 2, 62, 255);
		for (j, s) in TYPES.iter().enumerate() {
			let x = EDGE + j as i32 * (INNER / 6);
			label(c, x, 266, s);
			if self.category == j {
				c.swatch(x, 280, LABEL.width(s, 1), 7, 3)
			}
		}
		label(
			c,
			EDGE,
			354,
			if self.folder != ROOT {
				"< Up"
			} else if self.qlen > 0 {
				"Clear"
			} else {
				"Root"
			},
		);
		label(
			c,
			597,
			354,
			if self.tag == 0 {
				"All tags"
			} else {
				TAGS[self.tag]
			},
		);
		super::solid::DOWN.draw(c, 808, 339);
		label(c, 961, 354, ["Name", "Type", "Size"][self.sort]);
		super::solid::DOWN.draw(c, 1113, 339);
		label(c, 1460, 354, "Select");
		if self.len == 0 {
			if cloud::state()[4] == 0
				&& self.folder == ROOT
				&& self.qlen == 0
				&& self.category != 5
				&& self.tag == 0
			{
				body(c, EDGE, 523, "Your library is empty");
				label(
					c,
					EDGE,
					625,
					"To import a book, swipe down from the top right and turn on Web.",
				);
				label(
					c,
					EDGE,
					706,
					"Open the address in a browser and upload your file.",
				);
			} else {
				body(c, EDGE, 523, "No matching files")
			}
		}
		for (j, &i) in self.ids[self.top..self.len].iter().take(PAGE).enumerate() {
			let (x, y, w, h) = self.row_pos(j);
			let (name, f) = cloud::row(i.into());
			let [_, size, k] = details(i.into());
			let tag = model.tag(i.into());
			let mut s = Line::new();
			let _ = write!(s, "{}   /   {}", kind(k), status(f));
			if tag > 0 {
				let _ = write!(s, "   /   {}", TAGS[tag]);
			}
			if self.grid {
				if k == 1 {
					super::workspace::controls::frame(c, x, y, w, h, 16);
					super::solid::FOLDER.draw(c, x + 53, y + 60);
					label(c, x + 101, y + 73, shelf_name(&name, w - 245).as_str());
				} else {
					let scale = if h >= 740 {
						4
					} else if h >= 580 {
						3
					} else {
						2
					};
					let left = x + (w - 120 * scale) / 2;
					let top = y + (h - 130 - 150 * scale).max(0) / 2;
					if !model.cover(c, i.into(), left, top, scale as usize) {
						super::screens::outline(c, left, top, 120 * scale, 150 * scale);
						let mid = top + 75 * scale;
						super::workspace::controls::file(c, x + w / 2 - 43, mid - 98, k);
						text::draw_centered(&BOLD, c, x + w / 2, mid + 45, kind(k), -1, 255);
						if size > 0 {
							let mut bytes = Line::new();
							let _ = write!(bytes, "{} KiB", size.div_ceil(1024));
							text::draw_centered(
								&LABEL,
								c,
								x + w / 2,
								mid + 103,
								bytes.as_str(),
								0,
								255,
							);
						}
					}
					label(
						c,
						x + 12,
						y + h - 76,
						shelf_name(&name, w - if f & 1 != 0 { 148 } else { 99 }).as_str(),
					);
					label(c, x + 12, y + h - 24, status(f));
					if tag > 0 {
						if LABEL.width(status(f), 1) + LABEL.width(TAGS[tag], 1) + 15 < w {
							text::draw_right(&LABEL, c, x + w, y + h - 24, TAGS[tag], 255);
						}
					}
				}
			} else {
				if k == 1 || !model.cover(c, i.into(), x + 8, y + 45, 1) {
					super::workspace::controls::file(c, x + 18, y + 72, k);
				}
				label(c, x + 157, y + 105, shelf_name(&name, 890).as_str());
				label(c, x + 157, y + 168, s.as_str());
				let mut bytes = Line::new();
				let _ = write!(bytes, "{} KiB", size.div_ceil(1024));
				if k != 1 && size > 0 {
					text::draw_right(&LABEL, c, x + w - 178, y + 108, bytes.as_str(), 255);
				}
				rule_shelf(c, x, y + h - 1, w);
			}
			let menu_y = if self.grid && k != 1 {
				y + h - 76
			} else {
				y + if self.grid { 72 } else { 97 }
			};
			if f & 1 != 0 {
				super::solid::STAR.draw(c, x + w - 102, menu_y - 15);
			}
			super::solid::MORE.draw(c, x + w - 44, menu_y - 15);
			let (p, total) = model.progress(i.into());
			if total > 0 && k != 1 {
				let pct = ((p as u64 + 1) * 100 / total as u64).min(100) as i32;
				let (start, yy, line_w) = if self.grid {
					(x + 20, y + h - 119, w - 40)
				} else {
					(x + w - 320, y + h - 53, 183)
				};
				rule_shelf(c, start, yy, line_w);
				c.fill_rect(start, yy - 3, line_w * pct / 100, 7, 255);
			}
		}
		if self.top > 0 {
			label(c, EDGE, 1955, "Previous")
		}
		if self.top + PAGE < self.len {
			label(c, 1500, 1955, "Next")
		}
		let mut line = Line::new();
		let _ = write!(
			line,
			"{} / {}",
			self.top / PAGE + 1,
			self.len.div_ceil(PAGE).max(1)
		);
		text::draw_centered(&LABEL, c, 810, 1950, line.as_str(), 0, 255);
		button(c, 950, 1887, 310, "Sync details");
		let state = cloud::state();
		label(
			c,
			EDGE,
			2065,
			if !self.notice.is_empty() {
				self.notice
			} else if state[5] != 0 && (2..=7).contains(&state[0]) {
				"Syncing..."
			} else if state[1] != 0 {
				"Check sync status"
			} else {
				""
			},
		);
		if let Some(choice) = self.choices {
			let (values, selected): (&[&str], usize) = match choice {
				Choices::Tags => (
					&["All tags", "Work", "Study", "Personal", "Creative"],
					self.tag,
				),
				Choices::Assign(i) => (&TAGS, model.tag(i)),
				Choices::Sort => (&["Name", "Type", "Size"], self.sort),
			};
			fly(
				c,
				477,
				388,
				680,
				80 + values.len() as i32 * 130,
				if matches!(choice, Choices::Sort) {
					910
				} else {
					676
				},
				false,
			);
			for (r, s) in values.iter().enumerate() {
				let y = 513 + r as i32 * 130;
				body(c, 530, y, s);
				if r == selected {
					super::workspace::controls::check(c, 1010, y - 38, true)
				}
			}
		}
		if let Some((j, i)) = self.popup {
			if self.top + j >= self.len || self.ids[self.top + j] as u32 != i {
				self.popup = None;
				return;
			}
			let (x, y, a, up) = self.menu_rect(j);
			fly(c, x, y, 608, 720, a, up);
			let (raw, f) = cloud::row(i as usize);
			let tag = model.tag(i);
			for (r, s) in [
				shortened(&raw, 527),
				"Details",
				if f & 32 != 0 { "Restore" } else { "Rename" },
				"Move",
				"Duplicate",
				if f & 1 == 0 { "Favorite" } else { "Unfavorite" },
				if tag == 0 { "Tag +" } else { TAGS[tag] },
				"Local trash",
			]
			.iter()
			.enumerate()
			{
				if f & 32 != 0 && r > 2
					|| f & 6 != 0 && matches!(r, 2..=5) && f & 32 == 0
					|| r == 4 && cloud::kind(i as usize) == 1
					|| r == 7 && f & 8 != 0
				{
					continue;
				}
				let yy = y + 90 * r as i32;
				if r == 0 {
					body(c, x + 32, yy + 63, s)
				} else {
					rule_shelf(c, x + 30, yy, 540);
					label(c, x + 32, yy + 60, s)
				}
			}
		}
	}
	pub fn shelf_tap(&mut self, x: i32, y: i32, model: &mut Shell) -> Option<usize> {
		if self.mode == Mode::Search && (865..1525).contains(&x) && (379..485).contains(&y) {
			self.everywhere = !self.everywhere;
			return None;
		}
		if !self.plain() {
			return self.tap(x, y);
		}
		self.notice = "";
		if let Some(choice) = self.choices.take() {
			if (477..1157).contains(&x) && (428..1078).contains(&y) {
				let n = ((y - 428) / 130) as usize;
				match choice {
					Choices::Sort if n < 3 => {
						self.sort = n;
						self.top = 0
					}
					Choices::Tags => {
						self.tag = n;
						self.top = 0
					}
					Choices::Assign(i) => model.set_tag(i, n),
					_ => {}
				}
			}
			return None;
		}
		if let Some((j, i)) = self.popup.take() {
			let (left, top, _, _) = self.menu_rect(j);
			if !(left..left + 608).contains(&x) || !(top..top + 720).contains(&y) {
				return None;
			}
			let r = (y - top) / 90;
			let f = cloud::row(i as usize).1;
			if f < 0
				|| r == 0 || f & 6 != 0 && (2..=5).contains(&r) && f & 32 == 0
				|| r == 4 && cloud::kind(i as usize) == 1
				|| f & 32 != 0 && r > 2
				|| r == 7 && f & 8 != 0
			{
				return None;
			}
			self.selected = i;
			if r == 6 {
				self.choices = Some(Choices::Assign(i));
				return None;
			}
			self.mode = Mode::Details;
			if r != 1 {
				self.tap(445 + 730 * (r % 2), 853 + 140 * (r / 2));
			}
			return None;
		}
		if !(EDGE..1620 - EDGE).contains(&x) {
			return None;
		}
		if (85..205).contains(&y) {
			if x >= 1390 {
				model.toggle_grid()
			} else {
				self.search()
			}
			return None;
		}
		if (205..300).contains(&y) {
			self.category = ((x - EDGE) / (INNER / 6)) as usize;
			self.top = 0;
			self.qlen = 0;
			self.tag = 0;
			self.filter = match self.category {
				4 => Filter::Starred,
				5 => Filter::Bin,
				0 => Filter::Folder,
				_ => Filter::All,
			};
		} else if (300..380).contains(&y) {
			match x {
				0..=530 => {
					self.category = 0;
					self.tag = 0;
					self.tap(110, 410);
				}
				531..=892 => {
					self.choices = Some(Choices::Tags);
				}
				893..=1260 => {
					self.choices = Some(Choices::Sort);
				}

				_ => {
					self.tap(1400, 401);
				}
			}
		} else if (1850..2010).contains(&y) {
			if (570..950).contains(&x) {
				return None;
			}
			return self.tap(
				if x < 570 {
					180
				} else if x >= 1280 {
					1350
				} else {
					800
				},
				1620,
			);
		} else {
			for j in 0..PAGE {
				let (xx, yy, w, h) = self.row_pos(j);
				if self.top + j >= self.len
					|| !(xx..xx + w).contains(&x)
					|| !(yy..yy + h).contains(&y)
				{
					continue;
				}
				let i = self.ids[self.top + j] as u32;
				if x >= xx + w - 108
					&& (if self.grid && j >= self.folder_count {
						y >= yy + h - 129
					} else {
						y < yy + if self.grid { 128 } else { 160 }
					}) || self.filter == Filter::Bin
				{
					self.popup = Some((j, i));
				} else if details(i)[2] == 1 {
					self.category = 0;
					self.tag = 0;
					self.go(i)
				} else {
					self.open(i, model.progress(i).0)
				}
				break;
			}
		}
		None
	}
}
fn rule_shelf(c: &mut Canvas, x: i32, y: i32, w: i32) {
	c.fill_rect(x, y, w, 2, 255)
}
#[cfg(test)]
mod shelf_tests {
	use super::*;
	#[test]
	fn shelf_title_preserves_utf8_and_extension() {
		for s in [
			"Long_document_with_a_very_long_filename_for_grid.pdf",
			"Пример очень длинного названия файла.epub",
		] {
			let line = shelf_name(s.as_bytes(), 340);
			assert!(line.as_str().ends_with(s.rsplit_once('.').unwrap().1));
			assert!(line.as_str().contains("..."));
			assert!(LABEL.width(line.as_str(), 1) <= 340);
		}
		assert_eq!(shelf_name(b"Short.pdf", 340).as_str(), "Short.pdf");
	}
	#[test]
	fn dock_folder_layout_and_popups_are_bounded() {
		let mut b = Browser::new();
		b.grid = true;
		for folders in 0..=PAGE {
			b.folder_count = folders;
			for j in 0..PAGE {
				let (x, y, w, h) = b.row_pos(j);
				assert!(x >= EDGE && x + w <= 1620 - EDGE && y >= 380 && y + h <= 1850);
				let (px, py, anchor, _) = b.menu_rect(j);
				assert!(
					px >= EDGE
						&& px + 608 <= 1620 - EDGE
						&& py > 0 && py + 720 <= 2160
						&& anchor > px && anchor < px + 608
				);
				for k in 0..j {
					let (a, b, u, v) = b.row_pos(k);
					assert!(a + u <= x || x + w <= a || b + v <= y || y + h <= b);
				}
			}
		}
	}
	#[test]
	fn long_press_and_grid_open_exact_file() {
		let mut b = Browser::new();
		let mut s = Shell::new();
		s.load();
		b.len = 6;
		b.ids[..6].copy_from_slice(&[4, 11, 30, 3, 7, 9]);
		for grid in [false, true] {
			b.grid = grid;
			for j in 0..6 {
				let (x, y, w, h) = b.row_pos(j);
				let (mx, my, _, _) = b.menu_rect(j);
				assert!(mx >= 0 && mx + 608 <= 1620 && my >= 0 && my + 720 <= 2160);
				b.list_gesture(Gesture::Hold(x + 150, y + 50));
				assert_eq!(b.popup, Some((j, b.ids[j] as u32)));
				b.shelf_tap(35, 120, &mut s);
				assert!(!b.menu_open() && !b.showing());
				b.shelf_tap(x + w - 70, if grid { y + h - 76 } else { y + 40 }, &mut s);
				assert!(b.menu_open());
				b.dismiss();
				b.shelf_tap(x + 100, y + 100, &mut s);
				assert_eq!(b.viewer, Some((b.ids[j] as u32, 0)));
				b.view_tap(100, 50);
			}
		}
	}
	#[test]
	fn local_metadata_and_scope() {
		let mut s = Shell::new();
		s.load();
		let mut b = Browser::new();
		s.set_tag(7, 1);
		s.remember(7, 3, 12);
		s.bookmark(7, 3);
		s.remember(8, 0, 2);
		assert_eq!(s.tag(7), 1);
		b.folder = 9;
		b.search();
		b.shelf_tap(1010, 409, &mut s);
		b.key(Key::Char(b'k'));
		b.shelf_tap(990, 1710, &mut s);
		assert!(b.filter == Filter::Folder && b.folder == 9 && b.qlen == 1);
	}
}
