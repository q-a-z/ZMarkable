use super::*;
use crate::ui::{EDGE, INNER, dialog, solid};
const NAMES_SHORT: [&str; 8] = [
	"Recent",
	"This week",
	"Reading",
	"Tasks",
	"Pinned",
	"Quick notes",
	"Favorite apps",
	"Device",
];
const HIDDEN: u8 = 64;
const GRID: i32 = 598;
const HEIGHT: [i32; 3] = [238, 308, 380];
const SIZE_NAMES: [&str; 3] = ["Small", "Medium", "Large"];
fn size(v: u8) -> usize {
	((v >> 3) & 3).min(2) as usize
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Profiles {
	profile: usize,
	rows: [[u8; 8]; 6],
}
pub(super) struct Edit {
	current: Profiles,
	undo: Option<Profiles>,
	adding: bool,
}
impl Profiles {
	fn row(&self) -> [u8; 8] {
		self.rows[self.profile]
	}
	fn row_mut(&mut self) -> &mut [u8; 8] {
		&mut self.rows[self.profile]
	}
}
impl Edit {
	fn change(&mut self, f: impl FnOnce(&mut Profiles)) {
		let old = self.current;
		f(&mut self.current);
		if old != self.current {
			self.undo = Some(old);
		}
	}
}
#[derive(Copy, Clone)]
pub struct Tile {
	pub(super) x: i32,
	pub(super) y: i32,
	pub(super) w: i32,
	pub(super) h: i32,
	kind: usize,
	pub(super) ids: [u32; 3],
}
impl Tile {
	pub const EMPTY: Self = Self {
		x: 0,
		y: 0,
		w: 0,
		h: 0,
		kind: 0,
		ids: [u32::MAX; 3],
	};
	fn contains(self, x: i32, y: i32) -> bool {
		(self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
	}
	fn limit(self) -> usize {
		1 + usize::from(self.h >= HEIGHT[1]) + usize::from(self.h >= HEIGHT[2])
	}
}
fn icon(k: usize) -> solid::Icon {
	[
		solid::HISTORY,
		solid::CALENDAR,
		solid::BOOK,
		solid::LIST,
		solid::STAR,
		solid::PEN,
		solid::APPS,
		solid::DISPLAY,
	][k]
}
impl Shell {
	fn profiles(&self) -> Profiles {
		Profiles {
			profile: self.data[5] as usize,
			rows: core::array::from_fn(|i| self.data[16 + 8 * i..24 + 8 * i].try_into().unwrap()),
		}
	}
	pub(super) fn edit_widgets(&mut self) {
		self.edit_home = Some(Edit {
			current: self.profiles(),
			undo: None,
			adding: false,
		});
		self.menu = Menu::Widgets;
		self.flow();
	}
	pub fn moving_widgets(&self) -> bool {
		self.menu == Menu::Widgets && self.edit_home.as_ref().is_some_and(|e| !e.adding)
	}
	pub(super) fn row_layout(&self) -> [u8; 8] {
		self.edit_home
			.as_ref()
			.map_or_else(|| self.profiles().row(), |e| e.current.row())
	}
	pub(super) fn flow(&mut self) {
		let cols = if self.wide { 3 } else { 2 };
		let pitch = (INNER + 36) / cols;
		let mut col = 0;
		let mut y = GRID;
		let mut tallest = 0;
		self.tiles.fill(Tile::EMPTY);
		for (i, v) in self.row_layout().into_iter().enumerate() {
			if v & HIDDEN != 0 {
				continue;
			}
			let h = HEIGHT[size(v)];
			self.tiles[i] = Tile {
				x: EDGE + col * pitch,
				y,
				w: pitch - 36,
				h,
				kind: (v & 7) as usize,
				..Tile::EMPTY
			};
			tallest = tallest.max(h);
			col += 1;
			if col == cols {
				y += tallest;
				col = 0;
				tallest = 0;
			}
		}
	}
	pub fn move_widget(&mut self, from: (i32, i32), to: (i32, i32)) {
		if !self.moving_widgets() {
			return;
		}
		let hit = |p: (i32, i32)| self.tiles.iter().position(|t| t.contains(p.0, p.1));
		if let (Some(a), Some(b)) = (hit(from), hit(to)) {
			self.edit_home.as_mut().unwrap().change(|v| {
				let r = v.row_mut();
				if a < b {
					r[a..=b].rotate_left(1)
				} else if a > b {
					r[b..=a].rotate_right(1)
				}
			});
			self.flow();
		}
	}
	pub fn widget_touch(&mut self, x: i32, y: i32) {
		let Some(e) = self.edit_home.as_mut() else {
			self.menu = Menu::Closed;
			return;
		};
		if e.adding {
			if (200..1420).contains(&x) && (618..1498).contains(&y) {
				let k = ((y - 618) / 220 * 2 + (x - 200) / 610) as usize;
				e.change(|v| {
					let row = v.row_mut();
					if let Some(n) = row.iter().position(|b| (b & 7) as usize == k) {
						row[n] &= !HIDDEN;
					}
				});
			}
			e.adding = false;
		} else if matches!(self.menu, Menu::Profiles | Menu::WidgetSize(_)) {
			if (410..1210).contains(&x) && y >= 645 {
				let choice = ((y - 645) / 132) as usize;
				match self.menu {
					Menu::Profiles if choice < 6 => e.change(|v| v.profile = choice),
					Menu::WidgetSize(i) if choice < 3 => e.change(|v| {
						let b = &mut v.row_mut()[i];
						*b = (*b & !24) | (choice as u8) << 3;
					}),
					_ => {}
				}
			}
			self.menu = Menu::Widgets;
		} else if (120..226).contains(&y) && (x < 286 || x >= 1334) {
			if x >= 1334 {
				let p = e.current;
				if self.profiles() != p {
					self.data[5] = p.profile as u8;
					for (i, r) in p.rows.iter().enumerate() {
						self.data[16 + i * 8..24 + i * 8].copy_from_slice(r);
					}
					self.save();
				}
			}
			self.menu = Menu::Closed;
			self.edit_home = None;
		} else if (265..371).contains(&y) {
			match x {
				24..480 => self.menu = Menu::Profiles,
				500..895 if e.current.row().iter().any(|b| b & HIDDEN != 0) => e.adding = true,
				965..1240 => {
					if let Some(old) = e.undo.take() {
						e.current = old
					}
				}
				1270..1596 => e.change(|p| *p.row_mut() = store::preset_row(p.profile)),
				_ => {}
			}
		} else if let Some(i) = self.tiles.iter().position(|t| t.contains(x, y)) {
			let t = self.tiles[i];
			if y < t.y + 104 {
				if x >= t.x + t.w - 92 {
					e.change(|p| p.row_mut()[i] |= HIDDEN)
				} else if x >= t.x + t.w - 204 {
					self.menu = Menu::WidgetSize(i)
				}
			}
		}
		self.flow();
	}
	pub fn widgets(&mut self, c: &mut Canvas) {
		if self.edit_home.is_none() {
			self.edit_widgets();
		}
		clear(c, 0, 100, 1620, 2060);
		let e = self.edit_home.as_ref().unwrap();
		let p = e.current.profile;
		dialog::action(c, 24, 120, 262, "Cancel", false);
		text::draw_centered(&BOLD, c, 810, 190, "Customize Home", -1, 255);
		dialog::primary(c, 1334, 120, 262, "Done");
		controls::frame(c, EDGE, 278, 430, 80, 22);
		body(c, 64, 334, NAMES[p]);
		solid::DOWN.draw(c, 398, 318);
		if e.current.row().iter().any(|b| b & HIDDEN != 0) {
			dialog::action(c, 500, 265, 395, "+ Add widget", false)
		}
		if e.undo.is_some() {
			dialog::action(c, 965, 265, 275, "Undo", false)
		}
		if e.current.row() != store::preset_row(p) {
			dialog::action(c, 1270, 265, 326, "Reset", false)
		}
		label(
			c,
			EDGE,
			454,
			"Hold and drag to move. Tap S, M or L to resize. Tap X to hide.",
		);
		label(
			c,
			EDGE,
			533,
			if self.profiles() != e.current {
				"Preview   /   Done saves your changes."
			} else {
				"Preview   /   Choose a profile or edit the layout."
			},
		);
		let adding = e.adding;
		let row = e.current.row();
		if let Some((l, battery)) = self.preview {
			self.grid_cards(c, battery, l);
		}
		if adding {
			dialog::surface(c, 164, 470, 1292, 1080);
			head(c, 218, 566, "Add widget");
			solid::CLOSE.draw(c, 1365, 548);
			for k in 0..8 {
				let x = 200 + k as i32 % 2 * 610;
				let y = 618 + k as i32 / 2 * 220;
				controls::frame(c, x + 10, y + 8, 590, 202, 18);
				icon(k).draw(c, x + 65, y + 59);
				body(c, x + 119, y + 75, NAMES_SHORT[k]);
				if row.iter().any(|b| b & 71 == k as u8) {
					solid::CHECK.draw(c, x + 542, y + 60)
				} else {
					solid::NEW.draw(c, x + 542, y + 60)
				}
				// Preview the structure of each card without opening any books.
				match k {
					1 => {
						for j in 0..7 {
							text::draw_centered(
								&LABEL,
								c,
								x + 70 + j * 77,
								y + 157,
								["M", "T", "W", "T", "F", "S", "S"][j as usize],
								0,
								255,
							);
						}
					}
					3 => {
						controls::check(c, x + 41, y + 119, true);
						label(c, x + 112, y + 155, "Today's checklist");
					}
					5 => label(c, x + 41, y + 155, "+ New note     /     Drafts"),
					6 => {
						solid::CALCULATOR.draw(c, x + 70, y + 140);
						label(c, x + 119, y + 154, "Calculator");
						solid::TIMER.draw(c, x + 325, y + 140);
						label(c, x + 365, y + 154, "Timer");
					}
					7 => label(c, x + 41, y + 155, "Wi-Fi    /    Battery    /    Files"),
					_ => {
						label(
							c,
							x + 41,
							y + 155,
							match k {
								0 => "Last opened",
								2 => "Book progress",
								_ => "Starred files",
							},
						);
						rule(c, x + 360, y + 141, 175);
						c.fill_rect(x + 360, y + 137, 90, 9, 255);
					}
				}
			}
		} else if matches!(self.menu, Menu::Profiles | Menu::WidgetSize(_)) {
			let (values, selected, title): (&[&str], usize, &str) =
				if let Menu::WidgetSize(i) = self.menu {
					(
						&SIZE_NAMES,
						size(row[i]),
						NAMES_SHORT[(row[i] & 7) as usize],
					)
				} else {
					(&NAMES, p, "Profile")
				};
			dialog::surface(c, 410, 522, 800, 154 + 132 * values.len() as i32);
			head(c, 467, 606, title);
			for (i, name) in values.iter().enumerate() {
				let y = 645 + i as i32 * 132;
				rule(c, 462, y, 696);
				body(c, 467, y + 82, name);
				if selected == i {
					solid::CHECK.draw(c, 1108, y + 65)
				}
			}
		}
	}
	pub fn home(&mut self, c: &mut Canvas, info: &Info, l: Live) {
		if self.edit_home.is_some() {
			return;
		}
		self.dock_home(c);
		self.grid_cards(c, info.charge_percent, l);
	}
	fn grid_cards(&mut self, c: &mut Canvas, battery: Option<u8>, l: Live) {
		self.flow();
		let mut picks = [[u32::MAX; 3]; 3];
		let mut priority = [[usize::MAX; 3]; 3];
		for i in 0..cloud::state()[4].clamp(0, 512) as usize {
			let flags = cloud::row(i).1;
			if flags < 0 || flags & 32 != 0 || cloud::kind(i) == 1 {
				continue;
			}
			let pos = id(i as u32).and_then(|v| self.pos(&v)).unwrap_or(SIZE + i);
			for (g, ok) in [
				pos < SIZE && num(&self.data, pos + 68) > 0,
				matches!(cloud::kind(i), 3..=11),
				flags & 1 != 0,
			]
			.into_iter()
			.enumerate()
			{
				if ok && let Some(r) = priority[g].iter().position(|&n| n > pos) {
					priority[g][r..].rotate_right(1);
					priority[g][r] = pos;
					picks[g][r..].rotate_right(1);
					picks[g][r] = i as u32;
				}
			}
		}
		let row = self.row_layout();
		for (i, v) in row.into_iter().enumerate() {
			let t = self.tiles[i];
			if t.h == 0 {
				continue;
			}
			let Tile {
				x, y, w, h, kind, ..
			} = t;
			let edit = self.edit_home.is_some();
			if edit {
				controls::frame(c, x, y, w, h - 12, 18);
				for a in 0..2 {
					for b in 0..3 {
						c.fill_rect(x + 22 + a * 14, y + 35 + b * 14, 7, 7, 255)
					}
				}
				clipped(c, x + 61, y + 66, w - 265, NAMES_SHORT[kind]);
				controls::frame(c, x + w - 183, y + 15, 78, 74, 16);
				text::draw_centered(
					&BODY,
					c,
					x + w - 144,
					y + 68,
					["S", "M", "L"][size(v)],
					0,
					255,
				);
				solid::CLOSE.draw(c, x + w - 46, y + 51);
			} else {
				rule(c, x, y, w);
				icon(kind).draw(c, x + 34, y + 57);
				head(c, x + 89, y + 76, NAMES_SHORT[kind]);
				controls::chevron(c, x + w - 39, y + 55);
			}
			let x = x + 20;
			let w = w - 40;
			match kind {
				0 | 2 | 4 => {
					let ids = picks[kind / 2];
					self.tiles[i].ids = ids;
					if ids[0] == u32::MAX {
						label(
							c,
							x,
							y + 165,
							["Open Library", "Browse books", "Star files in Library"][kind / 2],
						);
					}
					for (r, id) in ids.into_iter().take(t.limit()).enumerate() {
						if id == u32::MAX {
							break;
						}
						let (name, _) = cloud::row(id as usize);
						let (p, n) = self.progress(id);
						let yy = y + 155 + r as i32 * 86;
						let reserve = if n > 0 { 115 } else { 0 };
						clipped(c, x, yy, w - reserve, raw(&name));
						if n > 0 {
							let mut value = Line::new();
							let _ =
								write!(value, "{}%", ((p as u64 + 1) * 100 / n as u64).min(100));
							text::draw_right(&LABEL, c, x + w, yy, value.as_str(), 255);
						}
					}
				}
				1 => {
					if let Some(d) = desk::date(l.utc) {
						let weekday = (self.today + 3) % 7;
						for r in 0..7 {
							let mid = x + (2 * r + 1) * w / 14;
							text::draw_centered(
								&LABEL,
								c,
								mid,
								y + 137,
								["M", "T", "W", "T", "F", "S", "S"][r as usize],
								0,
								255,
							);
							if let Some(date) = planner::at(self.today - weekday + r as u32) {
								let mut n = Line::new();
								let _ = write!(n, "{}", date.day);
								text::draw_centered(&BODY, c, mid, y + 193, n.as_str(), 0, 255);
							}
							if r as u32 == weekday {
								c.fill_rect(mid - 22, y + 204, 44, 5, 255);
							}
						}
						if t.limit() > 1 {
							let mut title = Line::new();
							let _ = write!(title, "{} {}", desk::MONTHS[d.month], d.year);
							label(c, x, y + 274, title.as_str());
							text::draw_right(&LABEL, c, x + w, y + 274, "+ Event", 255);
						}
						if t.limit() > 2
							&& let Some(k) = self.rows(self.today, 0).next()
						{
							clipped(c, x, y + 346, w, raw(&self.data[k + 6..k + ROW]));
						}
					} else {
						label(c, x, y + 165, "Date unavailable")
					}
				}
				3 => {
					if self.rows(self.today, 1).next().is_none() {
						label(c, x, y + 156, "+ Add a task")
					}
					for (r, k) in self.rows(self.today, 1).take(t.limit()).enumerate() {
						let yy = y + 156 + r as i32 * 86;
						controls::check(c, x, yy - 36, self.data[k + 5] != 0);
						clipped(c, x + 68, yy, w - 68, raw(&self.data[k + 6..k + ROW]));
					}
				}
				5 => {
					label(c, x, y + 156, "+ New note");
					for r in 1..t.limit() {
						if let Some(slot) = self.ordered(r - 1) {
							clipped(
								c,
								x,
								y + 156 + r as i32 * 86,
								w,
								self.note_name(slot).as_str(),
							);
						}
					}
				}
				6 => {
					for (j, name) in ["Calculator", "Stopwatch"].iter().enumerate() {
						if self.data[6] & (1 << j) != 0 {
							label(c, x + j as i32 * w / 2, y + 159, name);
						}
					}
					if self.data[6] == 0 {
						label(c, x, y + 159, "Choose in Apps")
					}
				}
				_ => {
					let mut s = Line::new();
					let _ = write!(s, "Wi-Fi   {}", desk::state(l.radio.wifi));
					clipped(c, x, y + 156, w, s.as_str());
					if t.limit() > 1
						&& let Some(n) = battery
					{
						let mut b = Line::new();
						let _ = write!(b, "Battery   {n}%");
						label(c, x, y + 242, b.as_str())
					}
					if t.limit() > 2 {
						let mut b = Line::new();
						let _ = write!(b, "{} documents", cloud::state()[4]);
						label(c, x, y + 328, b.as_str())
					}
				}
			}
		}
		if self.tiles.iter().all(|t| t.h == 0) {
			body(
				c,
				EDGE,
				GRID + 130,
				if self.edit_home.is_some() {
					"Use + Add widget to start."
				} else {
					"Choose Customize to add widgets."
				},
			);
		}
	}
	pub fn home_touch(&mut self, x: i32, y: i32, b: &mut Browser) -> Action {
		use Action::*;
		let Some(t) = self.tiles.iter().copied().find(|t| t.contains(x, y)) else {
			return None;
		};
		let dy = y - t.y;
		let dx = x - t.x - 20;
		let width = t.w - 40;
		let row = ((dy - 106).max(0) / 86) as usize;
		let item = dy >= 106 && row < t.limit();
		match t.kind {
			0 | 2 | 4 => {
				if item && t.ids[row] != u32::MAX {
					let id = t.ids[row];
					b.open(id, self.progress(id).0);
					Show(Page::Dashboard)
				} else if dy < 106 || t.ids[0] == u32::MAX {
					b.home_collection(t.kind);
					Show(Page::Home)
				} else {
					None
				}
			}
			1 | 3 => {
				self.offset = [0; 3];
				self.day = self.today;
				if self.today == 0 {
					return Show(Page::Day);
				}
				if t.kind == 1 {
					if (100..224).contains(&dy) {
						let slot = (dx * 7 / width).clamp(0, 6);
						self.day = self.today - (self.today + 3) % 7 + slot as u32;
					} else if t.limit() > 1 && (224..304).contains(&dy) && dx >= width - 168 {
						self.add_entry(0);
					}
				} else if dy >= 106 && !item {
					return None;
				} else if item {
					let task = self.rows(self.today, 1).nth(row);
					if let Some(k) = task {
						if dx < 70 {
							self.data[k + 5] ^= 1;
							self.save();
							return Show(Page::Dashboard);
						}
					} else if row == 0 {
						self.add_entry(1)
					} else {
						return None;
					}
				}
				Show(Page::Day)
			}
			5 => {
				if dy < 106 {
					self.draft_menu();
					return Show(Page::Dashboard);
				}
				if !item {
					return None;
				}
				if row == 0 {
					return self.new_draft(Page::Dashboard);
				}
				if let Some(slot) = self.ordered(row - 1) {
					self.select_draft(slot, Page::Dashboard)
				} else {
					None
				}
			}
			6 => {
				let i = usize::from(dx >= width / 2);
				self.app = if dy >= 106 && self.data[6] & (1 << i) != 0 {
					i + 1
				} else {
					0
				};
				Show(Page::Apps)
			}
			_ => Show(Page::Settings),
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	fn start() -> Shell {
		let mut s = Shell::new();
		s.load();
		s.today = 20804;
		s.flow();
		s
	}
	#[test]
	fn draft_layout_saves_only_on_done() {
		let mut s = start();
		let original = s.profiles();
		s.edit_widgets();
		s.widget_touch(740, 650);
		assert_eq!(s.row_layout()[0], 72);
		s.widget_touch(660, 650);
		s.widget_touch(200, 850);
		s.widget_touch(1100, 310);
		assert!(s.row_layout() == original.row());
		s.widget_touch(1420, 310);
		assert!(s.edit_home.as_ref().unwrap().undo.is_none());
		s.move_widget((100, 740), (920, 740));
		assert_eq!(s.row_layout()[0], 9);
		s.widget_touch(120, 155);
		assert!(s.profiles() == original && !s.modal());
		s.edit_widgets();
		s.widget_touch(705, 310);
		s.widget_touch(400, 910);
		assert!(s.row_layout()[6] == 10 && s.profiles() == original);
		s.widget_touch(1480, 175);
		assert_eq!(s.data[22], 10);
		s.edit_widgets();
		s.widget_touch(1430, 315);
		assert_eq!(s.row_layout()[6], 74);
		s.widget_touch(1100, 320);
		assert_eq!(s.row_layout()[6], 10);
	}
	#[test]
	fn cards_all_sizes_and_profiles() {
		let mut s = start();
		for p in 0usize..6 {
			for wide in [false, true] {
				s.wide = wide;
				s.data[5] = p as u8;
				for bits in 0..256 {
					for j in 0..8 {
						s.data[16 + 8 * p + j] =
							(j as u8) | 16 | if bits & (1 << j) == 0 { 0 } else { 64 };
					}
					s.flow();
					for (i, t) in s.tiles.iter().enumerate() {
						if t.h == 0 {
							continue;
						}
						assert!(
							t.x >= EDGE && t.x + t.w <= 1620 - EDGE && t.y + t.h <= 2160 - EDGE
						);
						for u in &s.tiles[..i] {
							assert!(u.h == 0 || u.y + u.h <= t.y || u.x + u.w <= t.x);
						}
					}
				}
			}
		}
	}
	#[test]
	fn tasks_and_notes() {
		let mut s = start();
		let mut b = Browser::new();
		assert_eq!(s.home_touch(1000, 1050, &mut b), Action::Write);
		assert!(s.editor.is_none());
		assert_eq!(s.home_touch(130, 1050, &mut b), Action::Show(Page::Day));
		assert_eq!(s.editor, Some((TASKS, 1)));
		let mut s = start();
		for j in 0..3 {
			let i = TASKS + j * ROW;
			put(&mut s.data, i, s.today);
			s.data[i + 4] = 2;
		}
		assert_eq!(
			s.home_touch(60, 1140, &mut b),
			Action::Show(Page::Dashboard)
		);
		assert_eq!(s.data[TASKS + 5], 0);
		assert_eq!(s.data[TASKS + ROW + 5], 1);
		assert_eq!(s.data[TASKS + 2 * ROW + 5], 0);
		assert_eq!(s.home_touch(60, 1195, &mut b), Action::None);
	}
	#[test]
	fn settings_and_home_share_editor() {
		let mut s = start();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		let before = s.profiles();
		assert_eq!(
			s.tap(Page::Settings, 1180, 630, &mut b, &mut panel, 0),
			Action::Show(Page::Settings)
		);
		assert!(s.moving_widgets());
		s.widget_touch(740, 650);
		s.widget_touch(120, 155);
		assert!(s.profiles() == before && !s.modal());
		s.edit_widgets();
		s.widget_touch(740, 650);
		s.widget_touch(80, 720);
		s.widget_touch(1100, 310);
		assert_eq!(s.row_layout(), before.row());
		s.widget_touch(1450, 170);
		assert!(s.profiles() == before && !s.modal());
	}
	#[test]
	fn calendar_and_app_destinations() {
		let mut s = start();
		let mut b = Browser::new();
		for wide in [false, true] {
			s.wide = wide;
			s.flow();
			let t = s.tiles[1];
			for d in 0..7 {
				let x = t.x + 20 + (2 * d + 1) * (t.w - 40) / 14;
				assert_eq!(s.home_touch(x, t.y + 159, &mut b), Action::Show(Page::Day));
				assert_eq!(s.day, s.today - (s.today + 3) % 7 + d as u32);
			}
			let a = s.tiles[4];
			for i in 0..2 {
				assert_eq!(
					s.home_touch(a.x + a.w * (1 + 2 * i) / 4, a.y + 156, &mut b),
					Action::Show(Page::Apps)
				);
				assert_eq!(s.app, i as usize + 1);
			}
		}
	}
	#[test]
	fn preview_home() {
		let mut s = start();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		let l = Live {
			utc: 1797404400,
			pen: 96,
			..Live::EMPTY
		};
		let info = Info {
			charge_percent: Some(94),
			voltage_mv: 0,
			uptime_s: 100,
			slot: "B",
			version: "host",
		};
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		for (i, (x, y)) in [
			(0, 0),
			(1420, 550),
			(710, 325),
			(400, 920),
			(635, 660),
			(820, 990),
			(230, 320),
			(820, 1100),
			(1440, 160),
			(1420, 550),
			(100, 160),
		]
		.into_iter()
		.enumerate()
		{
			if i > 0 {
				assert_eq!(
					s.tap(Page::Dashboard, x, y, &mut b, &mut panel, 0),
					Action::Show(Page::Dashboard)
				);
			}
			s.draw(&mut c, Page::Dashboard, &info, l, &mut b, 0, false);
			s.overlay(&mut c, &b);
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|v| 255 - v));
				std::fs::write(format!("{dir}/unified-{i}.pgm"), out).unwrap();
			}
		}
		assert_eq!(s.data[5], 3);
		assert!(s.docked(Page::Dashboard, &b) && !s.modal());
	}
}
