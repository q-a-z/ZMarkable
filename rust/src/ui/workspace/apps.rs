use super::*;
const KEYS: &[u8] = b"789/456*123-0.=+";
#[derive(Default)]
pub struct Calculator {
	input: [u8; 32],
	len: usize,
	pub(super) result: Option<f64>,
	pub(super) error: bool,
}
impl Calculator {
	pub const fn new() -> Self {
		Self {
			input: [0; 32],
			len: 0,
			result: None,
			error: false,
		}
	}
	fn evaluate(&self) -> Option<f64> {
		let mut sum = 0.;
		let mut term = 0.;
		let mut op = b'+';
		let mut i = 0;
		if self.input[0] == b'-' {
			op = b'-';
			i += 1;
		}
		loop {
			let start = i;
			while i < self.len && (self.input[i].is_ascii_digit() || self.input[i] == b'.') {
				i += 1
			}
			let v = raw(&self.input[start..i]).parse::<f64>().ok()?;
			match op {
				b'+' => {
					sum += term;
					term = v
				}
				b'-' => {
					sum += term;
					term = -v
				}
				b'*' => term *= v,
				b'/' if v != 0. => term /= v,
				_ => return None,
			}
			if i == self.len {
				let v: f64 = sum + term;
				return (v.is_finite() && v.abs() < 1e14).then_some(v);
			}
			op = self.input[i];
			i += 1;
		}
	}
	pub fn key(&mut self, b: u8) {
		if b == b'C' {
			*self = Self::new();
			return;
		}
		if b == b'=' {
			self.result = self.evaluate();
			self.error = self.result.is_none();
			return;
		}
		if let Some(v) = self.result.take() {
			self.len = 0;
			if b"+-*/".contains(&b) {
				let mut s = Line::new();
				let _ = write!(s, "{v:.9}");
				let t = s.as_str().trim_end_matches('0').trim_end_matches('.');
				self.len = t.len();
				self.input[..self.len].copy_from_slice(t.as_bytes());
			}
		}
		self.error = false;
		if b == 8 {
			self.len = self.len.saturating_sub(1)
		} else if self.len < 32 {
			self.input[self.len] = b;
			self.len += 1
		}
	}
}
impl Shell {
	pub fn apps_touch(&mut self, x: i32, y: i32, now: i64) {
		if self.app == 0 {
			if (0..1620).contains(&x) && (180..640).contains(&y) {
				let i = ((y - 180) / 230) as usize;
				if x >= 1240 {
					self.data[6] ^= 1 << i;
					self.save()
				} else {
					self.app = i + 1
				}
			}
			return;
		}
		if (85..180).contains(&y) && (0..475).contains(&x) {
			self.app = 0;
			return;
		}
		let button_x = (0..780).contains(&x) || (840..1620).contains(&x);
		if self.app == 1 {
			if (0..1620).contains(&x) && (700..1780).contains(&y) {
				self.calc
					.key(KEYS[(((y - 700) / 270) * 4 + x / 405) as usize])
			} else if button_x && (1800..1940).contains(&y) {
				self.calc.key(if x < 835 { b'C' } else { 8 })
			}
		} else if button_x && (1130..1270).contains(&y) {
			if x < 835 {
				if let Some(start) = self.running.take() {
					self.elapsed += now - start
				} else {
					self.running = Some(now)
				}
			} else if self.running.is_none() {
				self.elapsed = 0;
				self.lap = 0
			} else {
				self.lap = self.time(now)
			}
		}
	}
	fn time(&self, now: i64) -> i64 {
		self.elapsed + self.running.map_or(0, |t| now - t)
	}
	pub fn tick(&mut self, now: i64) -> bool {
		if self.app == 2 && self.running.is_some() && self.time(now) / 1000 != self.second {
			self.second = self.time(now) / 1000;
			return true;
		}
		false
	}
	pub fn apps(&self, c: &mut Canvas, now: i64) {
		if self.app == 0 {
			head(c, crate::ui::EDGE, 141, "Apps");
			for (i, s) in ["Calculator", "Stopwatch"].iter().enumerate() {
				let y = 180 + i as i32 * 230;
				rule(c, crate::ui::EDGE, y, crate::ui::INNER);
				controls::settings_icon(c, 32, y + 81, 12 + i);
				head(c, 142, y + 96, s);
				label(
					c,
					142,
					y + 164,
					if i == 0 {
						"Basic arithmetic"
					} else if self.running.is_some() {
						"Running"
					} else {
						"Elapsed time"
					},
				);
				controls::chevron(c, 1140, y + 115);
				controls::check(c, 1330, y + 90, self.data[6] & (1 << i) != 0);
				label(c, 1400, y + 125, "Favorite");
			}
			rule(c, crate::ui::EDGE, 640, crate::ui::INNER);
			return;
		}
		controls::arrow(c, 24, 128);
		label(c, 100, 141, "All apps");
		text::draw_centered(
			&BOLD,
			c,
			810,
			141,
			if self.app == 1 {
				"Calculator"
			} else {
				"Stopwatch"
			},
			0,
			255,
		);
		if self.app == 1 {
			let mut out = Line::new();
			if self.calc.error {
				let _ = out.write_str("Invalid expression");
			} else if let Some(v) = self.calc.result {
				let _ = write!(out, "{v:.9}");
			} else {
				let _ = out.write_str(raw(&self.calc.input[..self.calc.len]));
			}
			let s = out.as_str();
			let s = if self.calc.result.is_some() {
				s.trim_end_matches('0').trim_end_matches('.')
			} else {
				s
			};
			let font = if TITLE.width(s, 0) < 1500 {
				&TITLE
			} else if BOLD.width(s, 0) < 1500 {
				&BOLD
			} else {
				&LABEL
			};
			text::draw_right(
				font,
				c,
				1620 - crate::ui::EDGE,
				590,
				if s.is_empty() { "0" } else { s },
				255,
			);
			for (i, &k) in KEYS.iter().enumerate() {
				let x = 405 * (i % 4) as i32;
				let y = 700 + 270 * (i / 4) as i32;
				rule(
					c,
					x.max(crate::ui::EDGE),
					y,
					(x + 405).min(1620 - crate::ui::EDGE) - x.max(crate::ui::EDGE),
				);
				if x > 0 {
					c.fill_rect(x, y + 30, 2, 210, 255);
				}
				let (cx, cy) = (x + 202, y + 135);
				match k {
					b'*' => {
						controls::stroke(c, (cx - 18, cy - 18), (cx + 18, cy + 18), 6);
						controls::stroke(c, (cx + 18, cy - 18), (cx - 18, cy + 18), 6);
					}
					b'/' | b'-' | b'+' => {
						c.fill_rect(cx - 24, cy - 3, 48, 6, 255);
						if k == b'/' {
							for offset in [-17, 17] {
								c.fill_rect(cx - 4, cy + offset - 4, 8, 8, 255);
							}
						}
						if k == b'+' {
							c.fill_rect(cx - 3, cy - 24, 6, 48, 255);
						}
					}
					b'=' => {
						super::super::dialog::primary(c, x, y + 82, 405, "");
						for dy in [-12, 6] {
							super::clear(c, (cx - 24) as usize, (cy + dy) as usize, 48, 6);
						}
					}
					_ => text::draw_centered(&BOLD, c, x + 202, y + 153, raw(&[k]), 0, 255),
				}
			}
			button(c, 90, 1810, 690, "Clear");
			button(c, 840, 1810, 690, "Backspace");
		} else {
			for (i, t) in [self.time(now), self.lap].into_iter().enumerate() {
				let mut line = Line::new();
				let _ = write!(
					line,
					"{:02}:{:02}:{:02}",
					t / 3600000,
					t / 60000 % 60,
					t / 1000 % 60
				);
				if i == 0 {
					text::draw_centered(&TITLE, c, 810, 907, line.as_str(), 0, 255)
				} else if t > 0 {
					label(c, 330, 1490, "Last split");
					body(c, 830, 1490, line.as_str())
				}
			}
			text::draw_centered(&LABEL, c, 810, 710, "Elapsed time", 1, 255);
			super::super::dialog::primary(
				c,
				390,
				1140,
				360,
				if self.running.is_some() {
					"Pause"
				} else {
					"Start"
				},
			);
			button(
				c,
				870,
				1140,
				360,
				if self.running.is_some() {
					"Split"
				} else {
					"Reset"
				},
			);
		}
	}
}
