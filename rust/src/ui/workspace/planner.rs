use super::super::keyboard::{self, Key};
use super::*;
pub fn day(utc: u32) -> u32 {
	if utc < 1577836800 {
		0
	} else {
		((utc as i64 + settings::zone() as i64 * 3600) / 86400) as u32
	}
}
pub(super) fn at(d: u32) -> Option<desk::Date> {
	desk::date(
		(d as i64 * 86400 + 43200 - settings::zone() as i64 * 3600).clamp(0, u32::MAX as i64)
			as u32,
	)
}
const GROUPS: [&str; 3] = ["Schedule", "Tasks", "Notes"];
impl Shell {
	pub fn rows(&self, d: u32, g: usize) -> impl Iterator<Item = usize> + '_ {
		(TASKS..END)
			.step_by(ROW)
			.filter(move |&i| self.data[i + 4] == g as u8 + 1 && num(&self.data, i) == d)
	}
	fn begin_entry(&mut self, k: usize, g: usize) {
		self.editor = Some((k, g));
		self.layout = 0;
		self.entry.fill(0);
		self.entry.copy_from_slice(&self.data[k + 6..k + ROW]);
		self.len = raw(&self.entry).len();
	}
	pub fn entry_tap(&mut self, x: i32, y: i32) {
		let Some((k, g)) = self.editor else { return };
		if let Some(key) = keyboard::hit(self.layout, x, y) {
			match key {
				Key::Char(v) if self.len < 73 => {
					self.entry[self.len] = v;
					self.len += 1
				}
				Key::Back => self.len = self.len.saturating_sub(1),
				Key::Shift => self.layout = usize::from(self.layout != 1),
				Key::Symbols => self.layout = if self.layout == 2 { 0 } else { 2 },
				_ => {}
			}
		} else if (1670..1780).contains(&y) {
			if (crate::ui::EDGE..780).contains(&x) {
				self.editor = None
			} else if (840..crate::ui::RIGHT).contains(&x) && self.len != 0 {
				put(&mut self.data, k, self.day);
				self.data[k + 4] = g as u8 + 1;
				self.entry[self.len..].fill(0);
				self.data[k + 6..k + ROW].copy_from_slice(&self.entry);
				self.editor = None;
				self.save()
			}
		}
	}
	pub(super) fn add_entry(&mut self, g: usize) {
		let free = (TASKS..END).step_by(ROW).find(|&k| self.data[k + 4] == 0);
		if let Some(k) = free {
			self.begin_entry(k, g)
		} else {
			self.full = true
		}
	}
	pub fn planner_touch(&mut self, x: i32, y: i32) {
		if self.editor.is_some() {
			self.entry_tap(x, y);
			return;
		}
		if (85..216).contains(&y) {
			if (0..310).contains(&x) {
				self.day = self.day.saturating_sub(1)
			} else if x >= 1300 {
				self.day = self.day.saturating_add(1)
			} else {
				self.day = self.today
			}
			self.offset = [0; 3];
			return;
		}
		if x >= 995 {
			if (1190..1420).contains(&x) && (976..1082).contains(&y) {
				self.day = self.today;
				self.offset = [0; 3];
				return;
			}
			if let Some(d) = at(self.day) {
				let col = (x - 995) / 89;
				let week = (y - 434) / 85;
				let n = week * 7 + col - d.first as i32;
				if y >= 434 && col < 7 && (0..d.days as i32).contains(&n) {
					self.day = self.day + 1 - d.day + n as u32;
					self.offset = [0; 3]
				}
			}
			return;
		}
		if !(0..945).contains(&x) || !(240..240 + 610 * GROUPS.len() as i32).contains(&y) {
			return;
		}
		let g = ((y - 240) / 610) as usize;
		let row = (y - 240) % 610;
		if row < 110 {
			if x >= 770 {
				self.add_entry(g)
			} else {
				self.offset[g] = if self.offset[g] + 5 < self.rows(self.day, g).count() {
					self.offset[g] + 5
				} else {
					0
				};
			}
		} else {
			let selected = self
				.rows(self.day, g)
				.nth(self.offset[g] + ((row - 110) / 100) as usize);
			if let Some(k) = selected {
				if g == 1 && x < 225 {
					self.data[k + 5] ^= 1;
					self.save()
				} else {
					self.begin_entry(k, g)
				}
			}
		}
	}
	pub fn planner(&self, c: &mut Canvas) {
		if let Some((_, g)) = self.editor {
			head(c, crate::ui::EDGE, 480, GROUPS[g]);
			label(
				c,
				crate::ui::EDGE,
				565,
				if g == 0 {
					"Include the time in the entry"
				} else {
					"Day planner"
				},
			);
			let mut line = Line::new();
			super::super::dialog::field(c, crate::ui::EDGE, 600, crate::ui::INNER, 198);
			for (i, s) in self.entry[..self.len].chunks(38).enumerate() {
				label(c, 120, 675 + i as i32 * 76, raw(s));
			}
			let _ = write!(line, "{} / 73", self.len);
			label(c, crate::ui::EDGE, 864, line.as_str());
			keyboard::draw(c, self.layout);
			button(c, crate::ui::EDGE, 1670, 690, "Cancel");
			super::super::dialog::primary(c, 840, 1670, 690, "Save");
			return;
		}
		crate::ui::solid::LEFT.draw(c, 146, 150);
		crate::ui::solid::RIGHT.draw(c, 1466, 150);
		let Some(d) = at(self.day) else {
			label(c, 410, 163, "Set date and time first");
			return;
		};
		let mut s = Line::new();
		let _ = write!(s, "{} {} {}", d.day, desk::MONTHS[d.month], d.year);
		text::draw_centered(&BOLD, c, 810, 169, s.as_str(), 0, 255);
		for g in 0..3 {
			let y = 240 + 610 * g as i32;
			rule(c, crate::ui::EDGE, y, 944 - crate::ui::EDGE);
			head(c, crate::ui::EDGE, y + 72, GROUPS[g]);
			let n = self.rows(self.day, g).count();
			let mut count = Line::new();
			let _ = write!(
				count,
				"{} / {}",
				self.offset[g] / 5 + 1,
				n.div_ceil(5).max(1)
			);
			if n > 5 {
				label(c, 601, y + 70, count.as_str())
			}
			controls::frame(c, 840, y + 16, 80, 80, 22);
			crate::ui::solid::NEW.draw(c, 880, y + 56);
			if n == 0 {
				label(
					c,
					crate::ui::EDGE,
					y + 180,
					["No events", "No tasks", "No notes"][g],
				)
			}
			for (r, k) in self
				.rows(self.day, g)
				.skip(self.offset[g])
				.take(5)
				.enumerate()
			{
				let yy = y + 177 + 100 * r as i32;
				if g == 1 {
					controls::check(c, crate::ui::EDGE, yy - 36, self.data[k + 5] != 0)
				}
				clipped(
					c,
					if g == 1 { 112 } else { crate::ui::EDGE },
					yy,
					810,
					raw(&self.data[k + 6..k + ROW]),
				);
			}
		}
		rule(c, 995, 240, 625 - crate::ui::EDGE);
		head(c, 995, 312, "Calendar");
		for (j, a) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
			label(c, 1010 + j as i32 * 89, 410, a)
		}
		for i in 0..d.days {
			let n = i + d.first;
			let x = 1035 + 89 * (n % 7) as i32;
			let y = 487 + 85 * (n / 7) as i32;
			let mut s = Line::new();
			let _ = write!(s, "{}", i + 1);
			text::draw_centered(&LABEL, c, x, y, s.as_str(), 0, 255);
			if i + 1 == d.day {
				c.swatch(x - 25, y + 12, 50, 7, 3)
			}
		}
		button(c, 1190, 976, 230, "Today");
	}
}
