// Elan 0x62, coordinates after flip-pos-x and swap-axes on Ferrari.
// A gesture owns the entire contact. Never turn its release into a second tap.
use super::{
	canvas::Canvas,
	desk::{self, Live, label},
	screens::Line,
};
use core::fmt::Write;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
	Tap(i32, i32),
	Pull(i32),
	Tools,
	Paper,
	ToggleSide,
	RefreshBar,
	Up,
	Left,
	Right,
	Slide(i32),
	Close,
	Drawer,
	Browse,
	Down,
	Undo,
	Redo,
	Hold(i32, i32),
	Transform {
		from: (i32, i32),
		to: (i32, i32),
		ratio: i32,
	},
	Seek(i32),
	Preview(i32),
}
#[derive(Default)]
pub struct Touch {
	panel_offset: (i32, i32),
	edge: bool,
	start: Option<(u32, i32, i32, u32)>,
	end: (i32, i32),
	blocked: bool,
	distance: i32,
	pen: Option<u32>,
	seq: Option<u32>,
	multi: Multi,
	pub note_history: bool,
	anchor_used: bool,
	pub seeking: bool,
	pub widget_edit: bool,
	pub widget_drop: Option<((i32, i32), (i32, i32))>,
	preview: Option<(i32, u32)>,
}
pub fn rotate(x: i32, y: i32, dir: i32) -> (i32, i32) {
	match dir {
		1 => ((y - 472) * 4 / 3, 2159 - x * 4 / 3),
		2 => (1619 - x, 2159 - y),
		3 => (1619 - (y - 472) * 4 / 3, x * 4 / 3),
		_ => (x, y),
	}
}

#[derive(Default)]
struct Multi {
	slots: u32,
	last: u32,
	origin: [(i32, i32); 3],
	end: [(i32, i32); 3],
	excursion: i32,
	frames: u32,
	joined: u32,
	chord: bool,
}
impl Multi {
	fn finish(&self, ms: u32, allow_taps: bool) -> Option<Event> {
		let n = self.slots.count_ones();
		if allow_taps && ms <= 420 && self.excursion < 45 && self.frames >= 2 {
			return Some(if n == 2 { Event::Undo } else { Event::Redo });
		}
		if n != 2 || ms > 6000 {
			return None;
		}
		let pair = |p: [(i32, i32); 3]| {
			let [(x, y), (a, b), _] = p;
			(
				((x + a) / 2, (y + b) / 2),
				((x - a).pow(2) + (y - b).pow(2)).isqrt(),
			)
		};
		let (from, d0) = pair(self.origin);
		let (to, d1) = pair(self.end);
		let dx = (to.0 - from.0).abs();
		let dy = to.1 - from.1;
		if self.origin[0].1.max(self.origin[1].1) < 240
			&& dy > 130
			&& dy > dx
			&& (0..2).all(|i| self.end[i].1 - self.origin[i].1 > 90)
		{
			return Some(Event::Drawer);
		}
		if d0 < 44 || d1 < 20 {
			return None;
		}
		let ratio = if (d0 - d1).abs() < 32 {
			100
		} else {
			(100 * d1 / d0).clamp(25, 400)
		};
		(ratio != 100 || dx > 40 || dy.abs() > 40).then_some(Event::Transform { from, to, ratio })
	}
}
impl Touch {
	pub fn idle(&self) -> bool {
		self.start.is_none()
	}
	pub fn marker(&mut self, cycles: u32) {
		self.pen = Some(cycles);
		if self.start.is_some() {
			self.blocked = true;
		}
	}
	pub fn read_panel(
		&mut self,
		data: &[u8; 42],
		cycles: u32,
		seq: u32,
		dir: i32,
		quick: &Quick,
	) -> Option<Event> {
		self.panel_offset = quick.offset;
		self.read(data, cycles, seq, dir, quick.shown)
	}
	pub fn from_left(&self) -> bool {
		self.edge
	}
	pub fn read(
		&mut self,
		data: &[u8; 42],
		cycles: u32,
		seq: u32,
		dir: i32,
		panel: bool,
	) -> Option<Event> {
		let gap = self
			.seq
			.replace(seq)
			.is_some_and(|s| seq != s.wrapping_add(1));
		if data[0] != 0x62 || data[..34].iter().fold(0u8, |s, v| s.wrapping_add(*v)) != data[34] {
			self.blocked = true;
			return None;
		}
		let mask = data[1] as u32 | ((data[2] as u32 & 48) << 4);
		let palms = data[40] as u32 | ((data[41] as u32 & 3) << 8);
		if gap || mask & palms != 0 || mask.count_ones() > 3 {
			self.blocked = true;
		}
		if let Some(t) = self.pen {
			if cycles.wrapping_sub(t) < 8_000 * 180 && mask != 0 {
				self.blocked = true;
			} else {
				self.pen = None;
			}
		}
		if mask == 0 {
			self.preview = None;
			let start = self.start.take();
			let used = core::mem::take(&mut self.anchor_used);
			let multi = core::mem::take(&mut self.multi);
			if core::mem::take(&mut self.blocked) {
				return None;
			}
			let (_, x, y, t) = start?;
			let dt = cycles.wrapping_sub(t) / 8000;
			if multi.slots != 0 {
				return multi.finish(
					if self.note_history {
						cycles.wrapping_sub(multi.joined) / 8000
					} else {
						dt
					},
					!self.note_history,
				);
			}
			if used {
				return None;
			}
			let (ex, ey) = self.end;
			if self.widget_edit && !panel && y >= 598 && self.distance >= 48 {
				if (300..=8000).contains(&dt) {
					self.widget_drop = Some(((x, y), (ex, ey)));
				}
				return None;
			}
			if self.seeking
				&& dt <= 8000
				&& let Some((_, 1750..=1955, end)) = super::layout::View::Browse.drag(x, y, ex)
			{
				return Some(Event::Seek(end));
			}
			let dx = ex - x;
			let dy = ey - y;
			if self.distance < 38 && dt >= 800 && dt <= 2500 {
				return Some(Event::Hold(x, y));
			}
			if dt > 2000 {
				return None;
			}
			let (ox, oy) = self.panel_offset;
			if panel
				&& dy.abs() < 120
				&& let Some((a, b, end)) = super::layout::View::Quick.drag(x - ox, y - oy, ex - ox)
				&& slider(a, b)
			{
				return Some(Event::Slide(end + ox));
			}
			if self.distance < 48 && dt < 800 {
				return Some(Event::Tap(x, y));
			}
			if x >= 1080 && y < 175 && dy >= 110 && dy > dx.abs() {
				return Some(Event::Pull(x));
			}
			if y < 175 && dy >= 110 && dy > dx.abs() {
				return Some(Event::Close);
			}
			if dy > 135 && dy > dx.abs() {
				return Some(Event::Down);
			}
			if y >= 1970 && dy < -100 && -dy > dx.abs() {
				return Some(Event::Browse);
			}
			if dy < -125 && -dy > dx.abs() {
				return Some(Event::Up);
			}
			if dx.abs() >= 108 && dx.abs() * 2 > dy.abs() * 3 {
				self.edge = x <= 68 && dx >= 108 && ex >= 108;
				return Some(if dx < 0 { Event::Left } else { Event::Right });
			}
			return None;
		}
		if self.blocked {
			return None;
		}
		let mut points = [(0, 0); 3];
		let mut bits = mask;
		for p in &mut points {
			if bits == 0 {
				break;
			}
			let k = 3 + 3 * bits.trailing_zeros() as usize;
			bits &= bits - 1;
			let a = ((data[k] as i32 & 240) << 4) | data[k + 1] as i32;
			let b = ((data[k] as i32 & 15) << 8) | data[k + 2] as i32;
			if a > 2832 || b > 2064 {
				self.blocked = true;
				return None;
			}
			*p = rotate(
				(b * 1619 + 1032) / 2064,
				((2832 - a) * 2159 + 1416) / 2832,
				dir,
			);
		}
		let (x, y) = points[0];
		if self.start.is_none() {
			self.distance = 0;
		}
		if mask.count_ones() > 1 || self.multi.slots != 0 {
			let (first, sx, sy, t) = *self.start.get_or_insert((mask, x, y, cycles));
			let m = &mut self.multi;
			// In Note, history requires a stationary finger already held
			// before the tap. Fire only on return to that same contact ID.
			if self.note_history && first.count_ones() == 1 && mask & first != 0 {
				let pos = points[(mask & (first - 1)).count_ones() as usize];
				let drift = (pos.0 - sx).abs().max((pos.1 - sy).abs());
				if m.slots == 0 {
					m.chord = cycles.wrapping_sub(t) >= 8000 * 180 && self.distance <= 18;
				}
				if drift > 18 {
					m.chord = false;
				}
				if mask == first
					&& m.chord && m.slots != 0
					&& m.excursion <= 18
					&& m.frames >= 2
					&& cycles.wrapping_sub(m.joined) <= 8000 * 360
				{
					let action = if m.slots.count_ones() == 2 {
						Event::Undo
					} else {
						Event::Redo
					};
					*m = Multi::default();
					self.anchor_used = true;
					return Some(action);
				}
			} else {
				m.chord = false;
			}
			if mask.count_ones() > m.slots.count_ones() {
				if m.slots == 0 {
					m.joined = cycles;
				} else if cycles.wrapping_sub(m.joined) > 8000 * 100 || m.excursion > 18 {
					m.chord = false;
				}
				if mask & first != first
					|| mask & m.slots != m.slots
					|| m.last != m.slots
					|| self.distance > 65
					|| m.excursion > 45
					|| (!self.note_history && cycles.wrapping_sub(t) > 8_000 * 240)
				{
					self.blocked = true;
					return None;
				}
				m.slots = mask;
				m.origin = points;
				m.frames = 0;
			} else if mask & m.last != mask {
				self.blocked = true;
				return None;
			}
			m.last = mask;
			if mask == m.slots {
				m.frames += 1;
				m.end = points;
				for (p, q) in points.iter().zip(m.origin) {
					m.excursion = m.excursion.max((p.0 - q.0).abs()).max((p.1 - q.1).abs());
				}
			}
			return None;
		}
		if let Some((id, sx, sy, _)) = self.start {
			if mask != id {
				self.blocked = true;
			}
			self.distance = self.distance.max((x - sx).abs().max((y - sy).abs()));
		} else {
			self.distance = 0;
			self.start = Some((mask, x, y, cycles));
		}
		self.end = (x, y);
		if self.seeking
			&& !self.blocked
			&& let Some((_, sx, sy, t)) = self.start
			&& cycles.wrapping_sub(t) > 8000 * 170
			&& let Some((_, 1750..=1955, target)) = super::layout::View::Browse.drag(sx, sy, x)
			&& self
				.preview
				.is_none_or(|(px, t)| (px - x).abs() > 12 && cycles.wrapping_sub(t) > 8000 * 300)
		{
			self.preview = Some((x, cycles));
			return Some(Event::Preview(target));
		}
		None
	}
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
	Close,
	Wifi,
	Flight,
	Sync,
	Screenshot,
	Web,
	Lock,
	Light(i32),
	None,
}
const TRACK: i32 = 310;
const START: i32 = 925;
const STEP: i32 = 54;
fn slider(x: i32, y: i32) -> bool {
	(880..1510).contains(&x) && (252..370).contains(&y)
}
fn light(x: i32) -> Control {
	Control::Light(((x.clamp(START, START + STEP * 10) - START + STEP / 2) / STEP).clamp(0, 10))
}
pub fn hit(event: Event) -> Control {
	let (x, y) = match event {
		Event::Tap(x, y) => (x, y),
		Event::Slide(x) => return light(x),
		Event::Up => return Control::Close,
		_ => return Control::None,
	};
	if !(854..1530).contains(&x) || !(145..1007).contains(&y) || (y < 252 && x >= 1410) {
		return Control::Close;
	}
	if slider(x, y) {
		return light(x);
	}
	if !(880..1510).contains(&x) {
		return Control::None;
	}
	for (i, key) in TILES.iter().enumerate() {
		let (cx, top) = tile(i);
		if (x - cx).abs() < 98 && (top..top + 158).contains(&y) {
			return *key;
		}
	}
	Control::None
}
const TILES: [Control; 6] = [
	Control::Wifi,
	Control::Flight,
	Control::Lock,
	Control::Sync,
	Control::Web,
	Control::Screenshot,
];
fn solid_icon(c: &mut Canvas, index: usize, cx: i32, cy: i32) {
	use super::solid::*;
	[WIFI, FLIGHT, ROTATION, SYNC, WEB, CAPTURE][index].draw(c, cx, cy);
}
fn tile(i: usize) -> (i32, i32) {
	(983 + 209 * (i as i32 % 3), 375 + 174 * (i as i32 / 3))
}
#[cfg(not(test))]
pub(crate) fn web(action: i32, out: &mut [u8; 64]) -> i32 {
	unsafe extern "C" {
		fn web_control(action: i32, out: *mut u8) -> i32;
	}
	unsafe { web_control(action, out.as_mut_ptr()) }
}
#[cfg(test)]
pub(crate) fn web(_: i32, _: &mut [u8; 64]) -> i32 {
	0
}
fn field(s: &[u8]) -> &str {
	core::str::from_utf8(s.split(|b| *b == 0).next().unwrap_or_default()).unwrap_or_default()
}
pub struct Quick {
	anchor: i32,
	offset: (i32, i32),
	pub shown: bool,
	pub capture: bool,
	pub locked: bool,
	pub dir: i32,
	pub level: i32,
	pub message: &'static str,
}
impl Quick {
	pub(crate) fn layout_offset(&self) -> (i32, i32) {
		self.offset
	}

	pub const fn new() -> Self {
		Self {
			shown: false,
			capture: false,
			anchor: 0,
			offset: (0, 0),
			locked: true,
			dir: 0,
			level: 0,
			message: "",
		}
	}
	pub fn place(&mut self, x: i32) {
		// The top edge stays under the status strip, independent of swipe length.
		let left = 1620 - crate::ui::EDGE - 676;
		self.anchor = x.clamp(left + 65, 1620 - crate::ui::EDGE - 65);
		self.offset = (left - 854, 86 - 145);
	}
	pub fn control(&self, event: Event) -> Control {
		let (ox, oy) = self.offset;
		hit(match event {
			Event::Tap(x, y) => match super::layout::View::Quick.point(x - ox, y - oy) {
				Some((u, v)) => Event::Tap(u, v),
				None => return Control::None,
			},
			Event::Slide(x) => Event::Slide(x - ox),
			e => e,
		})
	}
	pub fn draw(&self, c: &mut Canvas, live: Live, flight: i32) {
		let (ox, oy) = self.offset;
		use super::text::{self, LABEL};
		use super::workspace::controls::frame;
		if self.anchor > 0 {
			super::workspace::fly(c, ox + 854, oy + 145, 676, 862, self.anchor, false);
		} else {
			super::dialog::surface(c, ox + 854, oy + 145, 676, 862);
		}
		super::solid::SUN.draw(c, ox + 919, oy + 211);
		label(c, ox + 979, oy + 226, "Brightness");
		let mut line = Line::new();
		let _ = write!(line, "{}%", self.level * 10);
		text::draw_right(&LABEL, c, ox + 1375, oy + 226, line.as_str(), 255);
		super::solid::CLOSE.draw(c, ox + 1460, oy + 210);
		let end = ox + START + STEP * self.level;
		c.fill_rect(ox + START, oy + TRACK - 2, STEP * 10, 4, 255);
		c.fill_rect(ox + START, oy + TRACK - 5, end - ox - START, 10, 255);
		for i in 0..=10 {
			c.fill_rect(ox + START + STEP * i - 1, oy + TRACK - 9, 3, 18, 255);
		}
		for y in -21i32..=21 {
			let dx = (441 - y * y).isqrt();
			c.fill_rect(end - dx, oy + TRACK + y, 2 * dx + 1, 1, 255);
		}
		let wifi = live.radio.wifi;
		let (sync, detail) = super::cloud::quick_status(wifi == 6 && flight == 0);
		let mut info = [0u8; 64];
		let online = web(0, &mut info) > 0;
		for (i, (title, on)) in [
			("Wi-Fi", flight != 1 && (2..=6).contains(&wifi)),
			("Airplane", flight == 1),
			("Lock", self.locked),
			("Sync", sync == Some(true)),
			("Web", online),
			("Capture", false),
		]
		.into_iter()
		.enumerate()
		{
			let (cx, y) = tile(i);
			let (cx, y) = (cx + ox, y + oy);
			if !on {
				frame(c, cx - 97, y, 194, 158, 26);
			}
			solid_icon(c, i, cx, y + 52);
			text::draw_centered(&LABEL, c, cx, y + 128, title, -1, 255);
			if on {
				for dy in 0i32..158 {
					let dy2 = dy - dy.clamp(26, 131);
					let half = 71 + (676 - dy2 * dy2).isqrt();
					for px in cx - half..cx + half {
						if px >= 0 && px < c.width as i32 && y + dy >= 0 && y + dy < c.height as i32
						{
							let j = (y + dy) as usize * c.width + px as usize;
							c.pixels[j] = 255 - c.pixels[j];
						}
					}
				}
			}
		}
		let name = super::wireless::connected_name();
		let state = if flight == 0 && matches!(wifi, 5 | 6) {
			name.as_str()
		} else {
			desk::state(wifi)
		};
		let mut fit = state;
		while LABEL.width(fit, 0) > 438 {
			fit = &fit[..fit.char_indices().last().unwrap().0];
		}
		LABEL.draw(c, ox + 893, oy + 760, "Wi-Fi", 0, 255);
		text::draw_right(&LABEL, c, ox + 1492, oy + 760, fit, 255);
		LABEL.draw(c, ox + 893, oy + 810, "Sync", 0, 255);
		text::draw_right(&LABEL, c, ox + 1492, oy + 810, detail, 255);
		if online {
			let mut addr = Line::new();
			let ip = field(&info);
			if !ip.is_empty() {
				let _ = write!(addr, "Wi-Fi   {}:8443", ip);
				LABEL.draw(c, ox + 893, oy + 850, addr.as_str(), -1, 255);
			}
			LABEL.draw(c, ox + 893, oy + 890, "USB    169.254.11.99:8443", -1, 255);
			LABEL.draw(c, ox + 893, oy + 930, "SHA-256", -1, 255);
			text::draw_right(&LABEL, c, ox + 1492, oy + 930, field(&info[32..]), 255);
			let mut key = Line::new();
			let pin = field(&info[16..]);
			if pin.len() == 5 && pin.bytes().all(|b| b.is_ascii_digit()) {
				let _ = write!(key, "{}  {}", &pin[..2], &pin[2..]);
			} else {
				let _ = write!(key, "{}", pin);
			}
			if self.message.is_empty() {
				LABEL.draw(c, ox + 893, oy + 978, "Web code", 0, 255);
				text::draw_right(&text::BOLD, c, ox + 1492, oy + 978, key.as_str(), 255);
			} else {
				LABEL.draw(c, ox + 893, oy + 978, self.message, -1, 255);
			}
		} else {
			LABEL.draw(
				c,
				ox + 893,
				oy + 904,
				if !self.message.is_empty() {
					self.message
				} else if flight == 2 {
					"Busy"
				} else {
					"Web off   /   USB + Wi-Fi"
				},
				0,
				255,
			);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	fn packet(a: u16, b: u16, mask: u8) -> [u8; 42] {
		let mut p = [0u8; 42];
		p[0] = 0x62;
		p[1] = mask;
		p[3] = ((a >> 8) << 4 | b >> 8) as u8;
		p[4] = a as u8;
		p[5] = b as u8;
		p[34] = p[..34].iter().copied().fold(0, u8::wrapping_add);
		p
	}
	fn replay(t: &mut Touch, frames: &[[u8; 42]]) -> Option<Event> {
		let mut out = None;
		for (i, p) in frames.iter().enumerate() {
			assert_eq!(out, None);
			out = t.read(p, 80000 * (1 + i as u32), i as u32, 0, false);
		}
		out
	}
	#[test]
	fn only_editor_accepts_sustained_widget_drag() {
		for (enabled, ms) in [(true, 450), (true, 150), (false, 450)] {
			let mut t = Touch::default();
			t.widget_edit = enabled;
			assert_eq!(t.read(&packet(1800, 230, 1), 0, 1, 0, false), None);
			t.read(&packet(1800, 1450, 1), 8000 * ms, 2, 0, false);
			let event = t.read(&packet(0, 0, 0), 8000 * (ms + 10), 3, 0, false);
			assert_eq!(t.widget_drop.is_some(), enabled && ms >= 300);
			assert_eq!(event, if enabled { None } else { Some(Event::Right) });
		}
	}
	#[test]
	fn edge_origin_does_not_leak_into_regular_swipes() {
		for (start, edge) in [(12, true), (210, false)] {
			let mut finger = Touch::default();
			let event = replay(
				&mut finger,
				&[
					packet(1400, start, 1),
					packet(1400, 600, 1),
					packet(0, 0, 0),
				],
			);
			assert_eq!(event, Some(Event::Right));
			assert_eq!(finger.from_left(), edge);
		}
	}
	#[test]
	fn quick_anchors_to_start_with_matching_hit_regions() {
		let mut q = Quick::new();
		let mut pixels = vec![0; 1620 * 2160];
		let mut canvas = Canvas::new(&mut pixels, 1620, 2160);
		for x in [1619, 1110, 1200, 1080] {
			q.place(x);
			q.shown = true;
			canvas.clear();
			q.draw(&mut canvas, Live::EMPTY, 1);
			let (dx, dy) = q.offset;
			assert_eq!((1530 + dx, 145 + dy), (1620 - crate::ui::EDGE, 86));
			assert_eq!(q.anchor, x.min(1620 - crate::ui::EDGE - 65));
			assert_eq!(canvas.ink_at(1192 + dx, 450 + dy), 255);
			assert_eq!(q.control(Event::Tap(1192 + dx, 450 + dy)), Control::Flight);
			assert_eq!(q.control(Event::Tap(983 + dx, 450 + dy)), Control::Wifi);
			assert_eq!(q.control(Event::Tap(1401 + dx, 450 + dy)), Control::Lock);
			assert_eq!(q.control(Event::Tap(983 + dx, 630 + dy)), Control::Sync);
			assert_eq!(q.control(Event::Tap(900 + dx, 140 + dy)), Control::Close);
			for n in 0..=10 {
				let xx = START + n * STEP + dx;
				assert_eq!(q.control(Event::Tap(xx, TRACK + dy)), Control::Light(n));
				assert_eq!(q.control(Event::Slide(xx)), Control::Light(n));
			}
		}
	}
	#[test]
	fn edge_swipe_or_tap_once() {
		let up = packet(0, 0, 0);
		let start = packet(2832, 2064, 1);
		assert_eq!(
			replay(&mut Touch::default(), &[start, up]),
			Some(Event::Tap(1619, 0))
		);
		assert_eq!(
			replay(&mut Touch::default(), &[start, packet(2400, 2000, 1), up]),
			Some(Event::Pull(1619))
		);
		assert_eq!(
			replay(
				&mut Touch::default(),
				&[packet(2832, 100, 1), packet(2400, 100, 1), up]
			),
			Some(Event::Close)
		);
		assert_eq!(
			replay(&mut Touch::default(), &[start, packet(2832, 1100, 1), up]),
			Some(Event::Left)
		);
	}
	#[test]
	fn discard_ambiguous_contacts() {
		let up = packet(0, 0, 0);
		let start = packet(1800, 1200, 1);
		let mut palm = start;
		palm[40] = 1;
		let mut bad = start;
		bad[34] ^= 1;
		for p in [
			bad,
			palm,
			packet(1800, 1200, 3),
			packet(3000, 1200, 1),
			packet(1800, 1200, 2),
		] {
			assert_eq!(replay(&mut Touch::default(), &[start, p, start, up]), None);
		}
		let mut t = Touch::default();
		t.marker(0);
		assert_eq!(replay(&mut t, &[start, up]), None);
		t.read(&start, 8000000, 2, 0, false);
		assert_eq!(t.read(&up, 8500000, 4, 0, false), None);
	}
	#[test]
	fn solid_masks_fit_and_invert() {
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		let q = Quick::new();
		let mut live = Live::default();
		live.radio.wifi = 6;
		q.draw(&mut c, live, 0);
		for (i, control) in TILES.iter().enumerate() {
			let (x, y) = tile(i);
			assert_eq!(q.control(Event::Tap(x, y + 52)), *control);
			let mut icon = [0; 64 * 64];
			solid_icon(&mut Canvas::new(&mut icon, 64, 64), i, 32, 32);
			let coverage = icon.iter().filter(|&&v| v == 255).count();
			assert!((350..2400).contains(&coverage));
			let active = matches!(control, Control::Wifi | Control::Lock);
			for (j, value) in icon.iter().enumerate() {
				let actual = c.ink_at(x - 32 + (j % 64) as i32, y + 20 + (j / 64) as i32);
				assert_eq!(actual, if active { 255 - value } else { *value });
			}
		}
	}
	#[test]
	fn active_tile_matches_touch_target() {
		let mut buf = std::vec![0;1620*2160];
		let mut c = Canvas::new(&mut buf, 1620, 2160);
		let mut live = Live::default();
		let mut panel = Quick::new();
		panel.level = 4;
		for wifi in [1, 5, 6] {
			live.radio.wifi = wifi;
			panel.draw(&mut c, live, 0);
			if matches!(wifi, 5 | 6) {
				assert_eq!(super::super::wireless::connected_name().as_str(), "Sample");
				assert!(
					c.pixels
						.chunks_exact(1620)
						.skip(722)
						.take(43)
						.any(|line| line[1250..1495].contains(&255))
				);
				assert!(
					!c.pixels
						.chunks_exact(1620)
						.skip(954)
						.take(36)
						.any(|line| line[899..1410].contains(&255))
				);
			}
			assert_eq!(
				c.ink_at(923, 432),
				if matches!(wifi, 5 | 6) { 255 } else { 0 }
			);
			assert_eq!(hit(Event::Tap(983, 432)), Control::Wifi);
			if let Ok(dir) = std::env::var("QUICK_PREVIEW") {
				let mut out = std::vec::Vec::new();
				for y in 125..1130 {
					for x in 720..1570 {
						out.push(255 - c.ink_at(x, y));
					}
				}
				std::fs::write(std::format!("{dir}/quick{wifi}.gray"), out).unwrap();
			}
		}
	}
	#[test]
	fn panel_replaces_only_its_surface() {
		let mut pixels = vec![255; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		let mut q = Quick::new();
		q.message = "Turn off airplane mode first";
		q.draw(&mut c, Live::default(), 1);
		for (i, &v) in c.pixels.iter().enumerate() {
			if !(854..1530).contains(&(i % 1620)) || !(145..1007).contains(&(i / 1620)) {
				assert_eq!(v, 255);
			}
		}
		assert_eq!(c.ink_at(854, 145), 255);
		assert_eq!(c.ink_at(880, 230), 0);
	}
	#[test]
	fn modal_hit_regions() {
		for (x, y) in [
			(739, 500),
			(1550, 820),
			(900, 144),
			(900, 1110),
			(1410, 220),
		] {
			assert_eq!(hit(Event::Tap(x, y)), Control::Close);
		}
		for (x, y, key) in [
			(983, 440, Control::Wifi),
			(1192, 440, Control::Flight),
			(1401, 440, Control::Lock),
			(983, 622, Control::Sync),
			(1192, 622, Control::Web),
			(1401, 622, Control::Screenshot),
			(950, 960, Control::None),
		] {
			assert_eq!(hit(Event::Tap(x, y)), key);
		}
		for n in 0..=10 {
			assert_eq!(hit(Event::Tap(START + n * STEP, TRACK)), Control::Light(n));
		}
		assert_eq!(hit(Event::Slide(0)), Control::Light(0));
		assert_eq!(hit(Event::Slide(1619)), Control::Light(10));
		assert_eq!(rotate(0, 472, 1), (0, 2159));
		assert_eq!(rotate(1619, 2159, 2), (0, 0));
		assert_eq!(rotate(0, 472, 3), (1619, 0));
	}
}

#[cfg(test)]
mod gestures {
	use super::*;
	fn frame(contacts: &[(usize, u16, u16)]) -> [u8; 42] {
		let mut b = [0u8; 42];
		b[0] = 0x62;
		for &(slot, x, y) in contacts {
			if slot < 8 {
				b[1] |= 1 << slot;
			} else {
				b[2] |= 16 << (slot - 8);
			}
			let a = 2832 - y;
			let k = 3 + 3 * slot;
			b[k] = ((a >> 8) << 4 | x >> 8) as u8;
			b[k + 1] = a as u8;
			b[k + 2] = x as u8;
		}
		b[34] = b[..34].iter().copied().fold(0, u8::wrapping_add);
		b
	}
	fn run(frames: &[[u8; 42]]) -> Option<Event> {
		let mut t = Touch::default();
		for (i, b) in frames.iter().enumerate() {
			assert_eq!(t.read(b, 80000 * i as u32, i as u32, 0, false), None);
		}
		t.read(
			&frame(&[]),
			80000 * frames.len() as u32,
			frames.len() as u32,
			0,
			false,
		)
	}
	#[test]
	fn staggered_release_one_action() {
		let a = frame(&[(2, 600, 700)]);
		let b = frame(&[(2, 600, 700), (9, 1100, 700)]);
		let c = frame(&[(2, 600, 700), (9, 1100, 700), (8, 850, 700)]);
		assert_eq!(run(&[a, b, b, a]), Some(Event::Undo));
		assert_eq!(run(&[a, b, c, c, b, a]), Some(Event::Redo));
		assert_eq!(run(&[a, b, b, a, b]), None);
		let mut palm = b;
		palm[41] = 2;
		assert_eq!(run(&[a, b, palm, b]), None);
	}
	#[test]
	fn note_anchor_survives_repeated_taps() {
		let mut t = Touch::default();
		t.note_history = true;
		let a = frame(&[(9, 1000, 800)]);
		let b = frame(&[(9, 1000, 800), (2, 700, 800)]);
		let c = frame(&[(9, 1000, 800), (2, 700, 800), (6, 400, 800)]);
		let mut seq = 0;
		let mut feed = |ms, f| {
			seq += 1;
			t.read(&f, ms * 8000u32, seq, 0, false)
		};
		assert_eq!(feed(0u32, a), None);
		assert_eq!(feed(300, b), None);
		assert_eq!(feed(315, b), None);
		assert_eq!(feed(380, a), Some(Event::Undo));
		assert_eq!(feed(490, b), None);
		assert_eq!(feed(515, c), None);
		assert_eq!(feed(530, c), None);
		assert_eq!(feed(560, b), None);
		assert_eq!(feed(580, a), Some(Event::Redo));
		assert_eq!(feed(595, frame(&[])), None);
	}
	#[test]
	fn note_pan_and_pinch_never_undo() {
		let a = frame(&[(9, 1000, 800)]);
		let b = frame(&[(9, 1000, 800), (2, 700, 800)]);
		let pan = frame(&[(9, 1055, 800), (2, 755, 800)]);
		let pinch = frame(&[(9, 1000, 800), (2, 500, 800)]);
		for (delay, end, moved) in [
			(0u32, b, false),
			(20, b, false),
			(25, pan, true),
			(300, pinch, true),
		] {
			let mut t = Touch::default();
			t.note_history = true;
			for (i, f) in [a, b, end, a].iter().enumerate() {
				assert_eq!(
					t.read(
						f,
						if i == 0 {
							0
						} else {
							(delay + 10 * i as u32) * 8000
						},
						i as u32,
						0,
						false
					),
					None
				);
			}
			let event = t.read(&frame(&[]), (delay + 60) * 8000, 4, 0, false);
			if moved {
				assert!(matches!(event, Some(Event::Transform { .. })));
			} else {
				assert_eq!(event, None);
			}
		}
	}
	#[test]
	fn directions_and_transform() {
		let a = frame(&[(1, 650, 800), (7, 1150, 800)]);
		let b = frame(&[(1, 400, 800), (7, 1400, 800)]);
		assert!(matches!(
			run(&[a, b]),
			Some(Event::Transform {
				ratio: 198..=202,
				..
			})
		));
		let edge = frame(&[(1, 650, 12), (7, 1150, 12)]);
		assert_eq!(run(&[edge, a]), Some(Event::Drawer));
		assert_eq!(
			run(&[frame(&[(1, 600, 2810)]), frame(&[(1, 630, 2300)])]),
			Some(Event::Browse)
		);
		assert_eq!(
			run(&[frame(&[(1, 600, 1200)]), frame(&[(1, 920, 1350)])]),
			Some(Event::Right)
		);
	}
}
