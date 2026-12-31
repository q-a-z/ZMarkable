//! One local, resumable setup flow. Credentials belong to the native forms.
use super::{
	canvas::Canvas,
	cloud,
	desk::{self, Live, body, label},
	dialog::{action, field},
	keyboard::{self, Key},
	marks,
	settings::{self, Panel},
	solid,
	text::TITLE,
	touch::{self, Event},
};
#[cfg(not(test))]
unsafe extern "C" {
	fn setup_record(bytes: *mut u8, write: i32) -> i32;
	fn setup_caps() -> i32;
}
pub(super) fn caps() -> i32 {
	#[cfg(not(test))]
	unsafe {
		return setup_caps();
	}
	#[cfg(test)]
	{
		3
	}
}
const TITLES: [&str; 9] = [
	"Welcome to ZMarkable",
	"Your tablet",
	"Display & sleep",
	"Writing",
	"Wi-Fi",
	"Cloud & Sync",
	"Remote access",
	"Try a gesture",
	"Ready to go",
];
const MAGIC: &[u8; 4] = b"ZSA1";
pub struct Wizard {
	data: [u8; 32],
	pub nested: bool,
	manual: bool,
	layout: usize,
	pub message: &'static str,
}
pub enum Effect {
	Paint,
	Form(Panel),
	Wifi,
	Web,
	Light(i32),
	Finish(bool),
}
pub fn link(c: &mut Canvas) {
	action(c, 460, 1996, 700, "Setup Assistant", false)
}
pub fn launch(x: i32, y: i32) -> bool {
	(460..1160).contains(&x) && (1996..2102).contains(&y)
}
fn ssh(l: Live) -> &'static str {
	if !super::access::has_key() {
		return "Off";
	}
	match l.radio.ssh {
		6 => "Listening",
		7 => "Stopped",
		0 => "Unavailable",
		-1 => "Error",
		_ => "Starting",
	}
}
fn account() -> &'static str {
	if caps() & 2 == 0 {
		"No server installed"
	} else if cloud::state()[3] != 0 {
		"Linked"
	} else {
		"Not linked"
	}
}
fn online() -> bool {
	touch::web(0, &mut [0; 64]) > 0
}
impl Wizard {
	pub const fn new() -> Self {
		Self {
			data: [0; 32],
			nested: false,
			manual: false,
			layout: 0,
			message: "",
		}
	}
	fn restore(&mut self) {
		if &self.data[..4] != MAGIC
			|| self.data[4] > 9
			|| self.data[5] > 24
			|| !self.data[6..30]
				.iter()
				.all(|b| *b == 0 || b.is_ascii_graphic() || *b == 32)
		{
			self.data = [0; 32];
			self.data[..4].copy_from_slice(MAGIC);
		}
	}
	pub fn load() -> Self {
		let mut s = Self::new();
		#[cfg(not(test))]
		unsafe {
			setup_record(s.data.as_mut_ptr(), 0);
		}
		s.restore();
		s
	}
	pub fn name(&self) -> &str {
		let n = core::str::from_utf8(&self.data[6..6 + self.data[5] as usize])
			.unwrap_or("")
			.trim();
		if n.is_empty() { "ZMarkable" } else { n }
	}
	pub fn start(&mut self) {
		self.manual = true;
		self.move_to(1);
	}
	pub fn browsing(&self) -> bool {
		self.nested && self.data[4] == 9
	}
	pub fn practicing(&self) -> bool {
		self.data[4] == 4 && !self.nested
	}
	pub fn active(&self) -> bool {
		self.data[4] != 0
	}
	fn move_to(&mut self, n: u8) {
		self.data[4] = n;
		self.layout = 0;
		self.message = "";
		#[cfg(not(test))]
		if unsafe { setup_record(self.data.as_mut_ptr(), 1) } != 0 {
			self.message = "Storage unavailable. Changes may not survive restart.";
		}
	}
	fn edit(&mut self, key: Key) {
		let i = self.data[5] as usize;
		match key {
			Key::Char(b) if i < 24 => {
				self.data[6 + i] = b;
				self.data[5] += 1;
				if self.layout == 1 {
					self.layout = 0
				}
			}
			Key::Back if i > 0 => {
				self.data[5] -= 1;
				self.data[5 + i] = 0
			}
			Key::Symbols => self.layout = if self.layout == 2 { 0 } else { 2 },
			Key::Shift => self.layout = if self.layout == 0 { 1 } else { 0 },
			_ => {}
		}
	}
	pub fn handle(&mut self, e: Event) -> Effect {
		use Effect::*;
		let step = self.data[4];
		let Event::Tap(x, y) = e else {
			if step == 8 {
				self.message = match e {
					Event::Left => "Swipe left detected",
					Event::Right => "Swipe right detected",
					Event::Transform { .. } => "Two-finger gesture detected",
					Event::Up => "Swipe up detected",
					Event::Down => "Swipe down detected",
					_ => "Try a horizontal swipe",
				};
			}
			return Paint;
		};
		if step == 2
			&& ((1980..2086).contains(&y)
				&& x < 1100 && ((80..440).contains(&x) || (600..1020).contains(&x))
				|| (68..174).contains(&y) && (1110..1540).contains(&x))
		{
			// Back and Skip discard uncommitted edits to the local label.
			self.data[5..30].copy_from_slice(&Self::load().data[5..30]);
		}
		if (1980..2086).contains(&y) {
			if (80..440).contains(&x) && step > 1 {
				self.move_to(step - 1)
			} else if (1100..1540).contains(&x) || (600..1020).contains(&x) && step < 9 {
				if step == 9 {
					self.move_to(0);
					return Finish(self.manual);
				}
				self.move_to(step + 1)
			}
			return Paint;
		}
		if step < 9 && (68..174).contains(&y) && (1110..1540).contains(&x) {
			self.move_to(9);
			return Paint;
		}
		if step == 9 && (1480..1586).contains(&y) && (250..1370).contains(&x) {
			return Form(Panel::Index);
		}
		if step == 2 {
			if let Some(key) = keyboard::hit(self.layout, x, y) {
				self.edit(key)
			}
			if (700..806).contains(&y) && (1230..1530).contains(&x) {
				self.data[5..30].fill(0)
			}
			if (1680..1786).contains(&y) && (420..1200).contains(&x) {
				return Form(Panel::Clock);
			}
		}
		if !(140..1480).contains(&x) {
			return Paint;
		}
		let slot = if (1000..1106).contains(&y) {
			0
		} else if (1290..1396).contains(&y) {
			1
		} else if (1580..1686).contains(&y) {
			2
		} else {
			return Paint;
		};
		match (step, slot) {
			(3, 0) => Light(((x - 140) * 11 / 1340).min(10)),
			(3, 1) => Form(Panel::Display),
			(3, 2) => Form(Panel::Power),
			(4, 0) => Form(Panel::Writing),
			(5, 0) => Wifi,
			(6, 0) if caps() & 2 != 0 => Form(Panel::Cloud(cloud::Form::account())),
			(6, 1) if cloud::state()[3] != 0 => Form(Panel::Cloud(Default::default())),
			(7, 0) => Form(Panel::Access),
			(7, 1) => Web,
			_ => Paint,
		}
	}
	pub fn draw(&self, c: &mut Canvas, l: Live, level: i32) {
		if self.nested {
			action(c, 550, 74, 520, "Back to setup", false);
			return;
		}
		c.clear();
		let step = self.data[4];
		marks::draw(c, 140, 120, 92);
		label(c, 242, 135, "ZMarkable   /   Setup Assistant");
		if step < 9 {
			action(c, 1110, 68, 430, "Skip remaining", false)
		}
		for i in 0..9 {
			c.fill_rect(
				90 + 160 * i,
				240,
				147,
				if i < step as i32 { 10 } else { 2 },
				255,
			)
		}
		TITLE.draw(c, 90, 480, TITLES[step as usize - 1], -3, 255);
		let row = |c: &mut Canvas, i: i32, icon: solid::Icon, title: &str, detail: &str| {
			let y = 860 + i * 176;
			icon.draw(c, 165, y - 17);
			body(c, 250, y, title);
			label(c, 870, y, detail);
		};
		let button =
			|c: &mut Canvas, i: i32, s: &str| action(c, 140, 1000 + i * 290, 1340, s, false);
		match step {
			1 => {
				body(c, 90, 618, "Make this space yours.");
				row(c, 0, solid::DISPLAY, "Personalize", "Name, time and screen");
				row(c, 1, solid::PEN, "Write", "Default tools and ink");
				row(c, 2, solid::WIFI, "Connect", "Wi-Fi and cloud");
				row(c, 3, solid::LOCK, "Choose access", "SSH and Web");
				label(c, 90, 1660, "Everything is optional. You can work offline.");
				label(
					c,
					90,
					1730,
					"Changes apply as you go. Revisit this guide in Settings.",
				);
			}
			2 => {
				label(c, 90, 628, "Local name in About   /   Up to 24 characters");
				field(c, 90, 700, 1100, 106);
				let name = self.name();
				let mut start = 0;
				while super::text::BODY.width(&name[start..], 0) > 1000 {
					start += 1;
				}
				body(c, 126, 770, &name[start..]);
				action(c, 1230, 700, 300, "Clear", false);
				keyboard::draw(c, self.layout);
				action(c, 420, 1680, 780, "Date & time", false);
			}
			3 => {
				body(c, 90, 618, "Choose a comfortable light level.");
				label(c, 140, 937, "Off");
				label(c, 1360, 937, "Bright");
				for i in 0..11 {
					let x = 140 + 1340 * i / 11;
					action(
						c,
						x,
						1000,
						121,
						["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"][i as usize],
						i == level,
					)
				}
				button(c, 1, "Display & start page");
				button(c, 2, "Power & sleep");
			}
			4 => {
				body(c, 90, 618, "Choose defaults for new notes and annotations.");
				let pen = settings::get(settings::PEN);
				row(
					c,
					0,
					solid::PEN,
					settings::TOOLS[pen],
					settings::TONES[settings::get(settings::SHADE)],
				);
				button(c, 0, "Writing settings");
				label(c, 140, 1320, "Pressure preview");
				super::brush::preview(c, pen, 1310);
				field(c, 90, 1400, 1440, 350);
				label(
					c,
					140,
					1810,
					"Try your pen above. Practice strokes are temporary.",
				);
			}
			5 => {
				body(c, 90, 618, "Connect now or stay offline.");
				row(c, 0, solid::WIFI, "Wi-Fi", desk::state(l.radio.wifi));
				button(c, 0, "Choose network");
				label(
					c,
					140,
					1340,
					"Select Scan, choose your network and enter the password.",
				);
				label(c, 140, 1420, "Use Back to setup when connected.");
			}
			6 => {
				body(c, 90, 618, "Your library");
				row(c, 0, solid::CLOUD, "rmfakecloud", account());
				if caps() & 2 == 0 {
					label(
						c,
						140,
						1060,
						"Local library. You can continue without an account.",
					)
				} else {
					button(c, 0, "Account & HTTPS server");
					if cloud::state()[3] != 0 {
						button(c, 1, "Sync preferences")
					} else if caps() & 4 != 0 {
						label(
							c,
							140,
							1340,
							"Use Link with code to enter a fresh device code.",
						)
					} else {
						label(
							c,
							140,
							1340,
							"Registration is disabled for this installation.",
						)
					}
				}
				label(c, 140, 1630, "Local drafts stay on this tablet.");
			}
			7 => {
				body(c, 90, 618, "You can skip this and work offline.");
				row(c, 0, solid::LOCK, "Computer access (SSH)", ssh(l));
				button(c, 0, "Manage computer access");
				button(
					c,
					1,
					if online() {
						"Turn off ZMarkable Web"
					} else {
						"Turn on ZMarkable Web"
					},
				);
				label(
					c,
					140,
					1500,
					"Web opens your files and screen in a browser.",
				);
				label(
					c,
					140,
					1580,
					"For Web, swipe down from the top right for sign-in details.",
				);
			}
			8 => {
				body(c, 90, 618, "Swipe left or right here to practice.");
				field(c, 90, 740, 1440, 480);
				solid::LEFT.draw(c, 220, 980);
				solid::RIGHT.draw(c, 1400, 980);
				body(c, 580, 992, "Turn a page");
				label(c, 90, 1360, "Reading   /   Tap the center for controls.");
				label(
					c,
					90,
					1460,
					"Notes   /   Pinch to zoom. Move with two fingers.",
				);
				label(
					c,
					90,
					1560,
					"Hold one finger and tap with one more to undo.",
				);
				label(c, 90, 1640, "Hold one and tap with two more to redo.");
			}
			_ => {
				body(c, 90, 618, self.name());
				action(c, 250, 1480, 1120, "All settings", false);
				row(c, 0, solid::WIFI, "Wi-Fi", desk::state(l.radio.wifi));
				row(c, 1, solid::CLOUD, "Cloud", account());
				row(c, 2, solid::LOCK, "SSH", ssh(l));
				row(c, 3, solid::WEB, "Web", if online() { "On" } else { "Off" });
				label(
					c,
					90,
					1670,
					"Tap Z to navigate. Swipe down from the top right for controls.",
				);
			}
		}
		let msg = if l.radio.storage < 0 {
			"Storage error. Changes may not survive restart."
		} else if l.radio.storage == 2 {
			"Saving..."
		} else {
			self.message
		};
		label(c, 90, 1890, msg);
		c.fill_rect(90, 1930, 1440, 2, 255);
		if step > 1 {
			action(c, 80, 1980, 360, "Back", false)
		}
		if step < 9 {
			action(c, 600, 1980, 420, "Skip", false)
		}
		action(
			c,
			1100,
			1980,
			440,
			match step {
				1 => "Get started",
				9 => "Finish",
				_ => "Continue",
			},
			true,
		);
	}
}

// Separate bit plane owned by Display. Never touches Notes, undo or sync.
pub struct Pad {
	bits: [u8; 1400 * 320 / 8],
	last: Option<(i32, i32)>,
}
impl Pad {
	pub const fn new() -> Self {
		Self {
			bits: [0; 1400 * 320 / 8],
			last: None,
		}
	}
	pub fn clear(&mut self) {
		self.bits.fill(0);
		self.last = None;
	}
	fn index(x: i32, y: i32) -> Option<usize> {
		if (110..1510).contains(&x) && (1415..1735).contains(&y) {
			Some(((y - 1415) * 1400 + x - 110) as usize)
		} else {
			None
		}
	}
	pub fn contains(x: i32, y: i32) -> bool {
		Self::index(x, y).is_some()
	}
	pub fn lift(&mut self) {
		self.last = None;
	}
	pub fn sample(
		&mut self,
		p: super::ink::Point,
		x: i32,
		y: i32,
		dir: i32,
		mut output: impl FnMut(usize, bool),
	) -> bool {
		if !p.contact || Self::index(x, y).is_none() {
			self.last = None;
			return false;
		}
		let (a, b) = self.last.replace((x, y)).unwrap_or((x, y));
		let n = (x - a).abs().max((y - b).abs()).max(1);
		let stamp = super::brush::Brush::current(1).stamp(p, p.pressure.into(), 0);
		let r = if p.erase { 28 } else { stamp.r };
		for j in 1..=n {
			let cx = a + (x - a) * j / n;
			let cy = b + (y - b) * j / n;
			for dy in -r..=r {
				for dx in -r..=r {
					if let Some(i) = Self::index(cx + dx, cy + dy) {
						let px = cx + dx;
						let py = cy + dy;
						if !p.erase && !stamp.covers(px, py, dx, dy) {
							continue;
						}
						let mask = 1 << (i % 8);
						if (self.bits[i / 8] & mask != 0) == !p.erase {
							continue;
						}
						self.bits[i / 8] ^= mask;
						// Inverse of touch_rotate. Landscape samples only three of four pixels.
						let (u, v) = match dir {
							1 => (((2159 - py) * 3 + 3) / 4, 472 + (px * 3 + 3) / 4),
							2 => (1619 - px, 2159 - py),
							3 => ((py * 3 + 3) / 4, 472 + ((1619 - px) * 3 + 3) / 4),
							_ => (px, py),
						};
						if touch::rotate(u, v, dir) == (px, py) {
							output((v * 1620 + u) as usize, !p.erase);
						}
					}
				}
			}
		}
		true
	}
	pub fn draw(&self, c: &mut Canvas) {
		for (i, &byte) in self.bits.iter().enumerate() {
			if byte != 0 {
				for j in 0..8 {
					if byte & (1 << j) != 0 {
						let k = (i * 8 + j) as i32;
						c.ink(110 + k % 1400, 1415 + k / 1400, 255)
					}
				}
			}
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn first_run_upgrade_resume_and_skip() {
		let mut w = Wizard::new();
		w.restore();
		assert!(!w.active());
		w.data[4] = 1;
		for step in 1..=8 {
			assert_eq!(w.data[4], step);
			assert!(matches!(w.handle(Event::Tap(800, 2020)), Effect::Paint));
			w.restore();
		}
		assert!(matches!(
			w.handle(Event::Tap(1300, 2020)),
			Effect::Finish(false)
		));
		w.restore();
		assert!(!w.active());
		w.start();
		w.handle(Event::Tap(1250, 110));
		assert_eq!(w.data[4], 9);
		w.handle(Event::Tap(250, 2010));
		assert_eq!(w.data[4], 8);
		w.handle(Event::Tap(1250, 110));
		assert!(matches!(
			w.handle(Event::Tap(1300, 2020)),
			Effect::Finish(true)
		));
	}
	#[test]
	fn routes_and_label() {
		let mut w = Wizard::load();
		w.start();
		w.handle(Event::Tap(1300, 2020));
		for _ in 0..30 {
			w.edit(Key::Char(b'A'))
		}
		assert_eq!(w.name().len(), 24);
		w.edit(Key::Back);
		assert_eq!(w.name().len(), 23);
		w.move_to(9);
		assert!(matches!(
			w.handle(Event::Tap(800, 1535)),
			Effect::Form(Panel::Index)
		));
		w.move_to(5);
		assert!(matches!(w.handle(Event::Tap(810, 1050)), Effect::Wifi));
		w.move_to(6);
		assert!(matches!(
			w.handle(Event::Tap(810, 1050)),
			Effect::Form(Panel::Cloud(_))
		));
		w.move_to(7);
		assert!(matches!(
			w.handle(Event::Tap(810, 1050)),
			Effect::Form(Panel::Access)
		));
		assert!(matches!(w.handle(Event::Tap(810, 1340)), Effect::Web));
		w.data[5] = 255;
		w.restore();
		assert!(!w.active());
		assert_eq!(w.name(), "ZMarkable");
	}
	#[test]
	fn practice_is_clipped_and_disposable() {
		let mut pad = Pad::new();
		let p = super::super::ink::Point {
			x: 0,
			y: 0,
			tilt: [0; 2],
			erase: false,
			pressure: 2800,
			in_range: true,
			contact: true,
		};
		assert!(!pad.sample(p, 50, 400, 0, |_, _| panic!()));
		assert!(pad.sample(p, 400, 1500, 0, |_, _| {}));
		assert!(pad.sample(p, 500, 1510, 0, |_, _| {}));
		assert!(pad.bits.iter().any(|b| *b != 0));
		pad.clear();
		assert!(pad.bits.iter().all(|b| *b == 0));
		for dir in 0..4 {
			pad.clear();
			let mut count = 0;
			pad.sample(p, 500, 1510, dir, |i, ink| {
				assert!(ink);
				assert!(i < 1620 * 2160);
				let (x, y) = touch::rotate((i % 1620) as i32, (i / 1620) as i32, dir);
				assert!((x - 500).abs() < 45 && (y - 1510).abs() < 45);
				count += 1;
			});
			assert!(count > 0);
		}
	}
	#[test]
	fn render_all() {
		let mut pixels = std::vec![0;1620*2160];
		let mut w = Wizard::load();
		for step in 1..=9 {
			w.move_to(step);
			let mut c = Canvas::new(&mut pixels, 1620, 2160);
			w.draw(&mut c, Live::EMPTY, 5);
			assert!(c.pixels[1980 * 1620..].iter().any(|&v| v > 0));
			assert!(TITLE.width(TITLES[step as usize - 1], -3) < 1440);
			if let Ok(dir) = std::env::var("SETUP_PREVIEW") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|v| 255 - v));
				std::fs::write(std::format!("{dir}/setup-{step}.pgm"), out).unwrap();
			}
		}
	}
}
