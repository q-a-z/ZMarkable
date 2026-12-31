//! Boot logo, notebook library and two built-in sample pages.

use core::fmt::Write;

#[cfg(test)]
use super::HEIGHT;
use super::WIDTH;
use super::shape::{self, Point};
use super::text::{self, BODY, LABEL, TITLE};
use super::{canvas::Canvas, marks};

/// The paper margin of the screens.
const MARGIN: i32 = 104;

/// A line of text made on the spot, for the values of the screen.
pub(super) struct Line {
	characters: [u8; 64],
	len: usize,
}

impl Line {
	pub(super) fn new() -> Self {
		Self {
			characters: [0; 64],
			len: 0,
		}
	}

	pub(super) fn as_str(&self) -> &str {
		core::str::from_utf8(&self.characters[..self.len]).unwrap_or("")
	}
}

impl Write for Line {
	fn write_str(&mut self, s: &str) -> core::fmt::Result {
		let room = self.characters.len() - self.len;
		let take = s.len().min(room);
		self.characters[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
		self.len += take;
		Ok(())
	}
}

// Fold: one opaque stroke per pleat. Use the same optical centre on both cards.
pub(super) const FOLD_CENTER: i32 = 1650;
pub(super) const fn pleat_radius(i: i32, asleep: bool) -> i32 {
	// Two swells separated by a shallow trough. Fixed-point cubic easing
	// keeps the extrema horizontal and matches the live and settled cards.
	if !asleep {
		let (a, b, lo, hi) = match i {
			0..=14 => (0, 14, 54, 352),
			15..=31 => (14, 31, 352, 58),
			32..=50 => (31, 50, 58, 242),
			_ => (50, 65, 242, 42),
		};
		let t = i - a;
		let n = b - a;
		return (lo + (hi - lo) * t * t * (3 * n - 2 * t) / (n * n * n)) & !1;
	}
	let mut extent = 0;
	let mut t = 0;
	while t <= 280 {
		let bow = t * (280 - t) / 90;
		let y = t / 2 + bow * (33 - i) / 64;
		if y.abs() > extent {
			extent = y.abs();
		}
		t += 1;
	}
	// Align the centre and the two ends with vertical LCDIF pixel pairs.
	(extent + 3) & !1
}
fn fold(c: &mut Canvas, asleep: bool, lines: bool) {
	c.clear();
	let mid = WIDTH as i32 / 2;
	marks::draw(c, mid, 620, 490);
	text::draw_centered(&TITLE, c, mid, 1030, marks::NAME, -2, 255);
	text::draw_centered(
		&LABEL,
		c,
		mid,
		1160,
		if asleep { "ASLEEP" } else { "STARTING" },
		7,
		255,
	);
	if !asleep {
		text::draw_centered(&LABEL, c, mid, 2104, "Powered by Zephyr OS", 1, 255);
	}
	if lines {
		for i in 0..66 {
			let r = pleat_radius(i, asleep);
			let centre = if asleep { 1732 } else { FOLD_CENTER };
			c.fill_rect(27 + i * 24, centre - r, 6, 2 * r, 255);
		}
	}
}
pub fn sleep_card(c: &mut Canvas) {
	fold(c, true, true)
}
pub fn boot_mark(c: &mut Canvas) {
	fold(c, false, false)
}
pub fn logo(c: &mut Canvas) {
	fold(c, false, true)
}

/// What the home screen tells about the tablet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info<'a> {
	/// The charge of the battery, in percent.
	pub charge_percent: Option<u8>,
	/// The voltage of the battery, in millivolts.
	pub voltage_mv: u32,
	/// How long the tablet has been on, in seconds.
	pub uptime_s: u64,
	/// The slot the image was started from.
	pub slot: &'a str,
	/// The version of the image.
	pub version: &'a str,
}

/// The battery: a bar with round corners and a cap, filled to the charge.
pub(super) fn the_battery(canvas: &mut Canvas<'_>, corner: Point, charge_percent: u8) {
	super::solid::battery(
		canvas,
		corner.x as i32,
		corner.y as i32,
		Some(charge_percent),
	);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Page {
	Logo = 1,
	Home = 2,
	Notes = 3,
	Grid = 4,
	Reader = 7,
	Day = 8,
	Wireless = 9,
	Book = 10,
	Settings = 11,
	Dashboard = 12,
	Apps = 13,
}

fn rule(c: &mut Canvas<'_>, y: i32, thickness: i32) {
	c.fill_rect(MARGIN, y, WIDTH as i32 - 2 * MARGIN, thickness, 255);
}

pub fn writing_header(c: &mut Canvas, slot: u32, pdf: bool) {
	use super::workspace::controls::{arrow, pen};
	c.clear();
	arrow(c, super::EDGE + 2, 90);
	LABEL.draw(c, super::EDGE + 75, 103, "Back", -1, 255);
	if pdf {
		text::draw_centered(&text::BOLD, c, 1110, 120, "Save", -1, 255);
		c.fill_rect(1228, 64, 2, 52, 255);
	}
	let mut name = Line::new();
	if pdf {
		let _ = write!(name, "Annotate");
	} else {
		let _ = write!(name, "Note {:02}", slot + 1);
	}
	text::draw_centered(&text::BOLD, c, 810, 120, name.as_str(), -1, 255);
	pen(c, super::RIGHT - 239, 64);
	LABEL.draw(c, super::RIGHT - 165, 103, "Toolbar", 1, 255);
	c.fill_rect(super::EDGE, 170, super::INNER, 2, 255);
}

pub fn note_action(c: &mut Canvas, local: bool) {
	text::draw_centered(&LABEL, c, 470, 103, "Templates", -1, 255);
	c.fill_rect(368, 125, 204, 2, 255);
	super::workspace::clear(c, 630, 60, 354, 84);
	text::draw_centered(
		&LABEL,
		c,
		807,
		103,
		if local {
			"Local note"
		} else {
			"Save to Library"
		},
		-1,
		255,
	);
	if !local {
		c.fill_rect(684, 125, 246, 2, 255);
	}
}
pub fn canvas_scale(c: &mut Canvas, step: u32) {
	let mut text = Line::new();
	let _ = write!(text, "{}%", (25600 + step / 2) / step);
	super::workspace::clear(c, 990, 60, 220, 86);
	text::draw_centered(&LABEL, c, 1100, 103, text.as_str(), 0, 255);
}
pub const SIDE_X: usize = 382;
pub const SIDE_W: usize = 856;
pub const SIDE_Y: usize = 1872;
pub const SIDE_H: usize = 112;
#[inline]
pub fn on_side(x: i32, y: i32) -> bool {
	let (a, b) = super::layout::bar();
	(a..a + SIDE_W as i32).contains(&x) && (b..b + SIDE_H as i32).contains(&y)
}
pub enum BarAction {
	Palette,
	Erase,
	Undo,
	Redo,
	Hide,
}
pub fn bar_action(x: i32) -> BarAction {
	match x - SIDE_X as i32 {
		0..=229 => BarAction::Palette,
		230..=350 => BarAction::Erase,
		351..=470 => BarAction::Undo,
		471..=590 => BarAction::Redo,
		591..=710 => BarAction::Hide,
		_ => BarAction::Palette,
	}
}
pub fn ink_dot(c: &mut Canvas, x: i32, y: i32, tone: usize, active: bool) {
	for dy in -45..=45 {
		for dx in -45..=45 {
			let r = dx * dx + dy * dy;
			if r <= 576 {
				if tone >= 3 {
					c.swatch(x + dx, y + dy, 1, 1, tone as u8 - 1)
				} else if (dx + dy * 3 + 256) % 16 < [16, 10, 6][tone] {
					c.ink(x + dx, y + dy, 255)
				}
			}
			if active && (961..=1156).contains(&r) {
				c.ink(x + dx, y + dy, 255)
			}
		}
	}
}
// The floating bar exchanges its pixels with the page only for presentation.
pub struct Side(pub [u8; SIDE_W * SIDE_H]);
impl Side {
	pub const fn new() -> Self {
		Self([0; SIDE_W * SIDE_H])
	}
	pub fn draw(&mut self, erase: bool) {
		Self::paint_bar(&mut self.0, erase)
	}
	pub(crate) fn paint_bar(pixels: &mut [u8], erase: bool) {
		use super::settings::*;
		use super::solid;
		use super::workspace::controls::pen;
		let c = &mut Canvas::new(pixels, SIDE_W, SIDE_H);
		c.clear();
		for y in 0i32..112 {
			let dy = (y - 55).abs().min(55);
			let inset = 56 - (3136 - dy * dy).isqrt();
			let w = if dy >= 53 {
				856 - 2 * inset
			} else {
				(inset - 53 + (2809 - dy * dy).isqrt()).abs() + 3
			};
			c.fill_rect(inset, y, w, 1, 255);
			c.fill_rect(856 - inset - w, y, w, 1, 255);
		}
		pen(c, 34, 29);
		LABEL.draw(c, 104, 68, "Tools", -1, 255);
		c.fill_rect(229, 24, 2, 64, 255);
		solid::ERASER.draw(c, 290, 55);
		if erase {
			c.swatch(257, 88, 64, 6, 6)
		}
		solid::UNDO.draw(c, 412, 55);
		solid::REDO.draw(c, 528, 55);
		solid::DOWN.draw(c, 651, 55);
		ink_dot(c, 779, 56, get(SHADE), false);
	}
	pub fn swap(&mut self, grey: &mut [u8]) {
		for (i, r) in self.0.chunks_exact_mut(SIDE_W).enumerate() {
			let (x, y) = super::layout::bar();
			let a = (y as usize + i) * WIDTH + x as usize;
			r.swap_with_slice(&mut grey[a..a + SIDE_W]);
		}
	}
}
pub fn tool_name() -> &'static str {
	match super::settings::get(super::settings::PEN) {
		4 => "Mech. pencil",
		n => super::settings::TOOLS[n],
	}
}
pub fn paper(c: &mut Canvas<'_>, _info: &Info<'_>) {
	writing_header(c, 0, false);
}

// Draw only into the isolated centre of the top bar. Never use the
// tablet fuel gauge or an Elan hover packet as the dock percentage.
pub fn pen_charge(c: &mut Canvas<'_>, value: i32) {
	c.clear();
	let mut line = Line::new();
	match value {
		0..=100 => {
			let _ = write!(line, "Pen  {}%", value);
		}
		-1 => {
			let _ = line.write_str("Pen  --");
		}
		_ => return,
	}
	text::draw_centered(&BODY, c, c.width as i32 / 2, 64, line.as_str(), 0, 255);
}

pub(super) fn outline(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, h: i32) {
	c.fill_rect(x, y, w, 2, 255);
	c.fill_rect(x, y + h - 2, w, 2, 255);
	c.fill_rect(x, y, 2, h, 255);
	c.fill_rect(x + w - 2, y, 2, h, 255);
}

// A small monochrome woodcut for the built-in field notebook.
fn landscape(c: &mut Canvas<'_>, left: i32, top: i32, w: i32, h: i32) {
	let sun = Point::new((left + w * 7 / 10) as f32, (top + h * 23 / 100) as f32);
	let r = w as f32 / 10.;
	let pad = Point::new(r, r);
	shape::fill(c, sun.sub(pad), sun.add(pad), 255, |p| {
		p.sub(sun).length() - r
	});
	for x in 0..w {
		let t = x * 1000 / w;
		let a = 325 + (t - 302).abs() * 3 / 4 + ((t % 87) - 43).abs() / 3;
		let b = 445 + (t - 780).abs() * 2 / 3 + ((t % 59) - 30).abs() / 3;
		let front = 670 + (t - 420).abs() / 4 + ((t / 2 % 97) - 48).abs() / 4;
		let bottom = top + h;
		let ridge = top + h * a.min(b) / 1000;
		let shore = top + h * front / 1000;
		c.fill_rect(left + x, ridge, 1, 3, 255);
		for y in ridge + 3..shore {
			let hatch = if a < b {
				(x + y) % 12 < 3
			} else {
				(x - y).rem_euclid(9) < 4
			};
			if hatch {
				c.ink(left + x, y, 255);
			}
		}
		c.fill_rect(left + x, shore, 1, bottom - shore, 255);
	}
}

fn grid(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, h: i32, step: usize) {
	for y in (y..y + h).step_by(step) {
		for x in (x..x + w).step_by(step) {
			c.fill_rect(x, y, 3, 3, 255);
		}
	}
}

#[cfg(test)]
pub fn draw(c: &mut Canvas, page: Page, info: &Info) {
	draw_live(c, page, info, super::desk::Live::EMPTY);
}
pub fn draw_live(c: &mut Canvas, page: Page, info: &Info, live: super::desk::Live) {
	match page {
		Page::Dashboard
		| Page::Apps
		| Page::Home
		| Page::Day
		| Page::Reader
		| Page::Book
		| Page::Wireless
		| Page::Settings => super::desk::draw(c, page, info, live),
		Page::Logo => logo(c),
		Page::Notes | Page::Grid => {
			super::desk::header(c, page, info, live);
			let notes = page == Page::Notes;
			TITLE.draw(
				c,
				MARGIN,
				415,
				if notes { "Field notes" } else { "Dot grid" },
				0,
				255,
			);
			text::draw_right(&LABEL, c, 1516, 415, if notes { "01" } else { "02" }, 255);
			if notes {
				landscape(c, MARGIN, 470, 1412, 540);
				LABEL.draw_uppercase(c, MARGIN, 1152, "Above the tree line", 4, 255);
				BODY.draw(
					c,
					MARGIN,
					1264,
					"The last ridge caught the morning light.",
					0,
					255,
				);
				for y in (1312..1928).step_by(100) {
					rule(c, y, 1);
				}
			} else {
				grid(c, MARGIN, 476, 1412, 1436, 48);
			}
			rule(c, 1960, 2);
			LABEL.draw(c, MARGIN, 2056, "SAMPLE PAGE", 4, 255);
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	use crate::ui::encode;

	/// A canvas of the panel that lives for the rest of the test.
	fn canvas() -> Canvas<'static> {
		let pixels: &'static mut [u8] = Box::leak(vec![0u8; WIDTH * HEIGHT].into_boxed_slice());
		Canvas::new(pixels, WIDTH, HEIGHT)
	}

	#[test]
	fn index_controls_match_icons() {
		use BarAction::*;
		for (x, expected) in [
			(490, Palette),
			(670, Erase),
			(790, Undo),
			(915, Redo),
			(1035, Hide),
			(1160, Palette),
		] {
			assert!(on_side(x, 1888));
			assert_eq!(
				core::mem::discriminant(&bar_action(x)),
				core::mem::discriminant(&expected)
			);
		}
		assert!(!on_side(120, 300));
		assert!(!on_side(800, 2008));
	}
	#[test]
	fn side_is_reversible_and_never_part_of_the_sheet() {
		let mut c = canvas();
		let mut side = Side::new();
		for pdf in [false, true] {
			writing_header(&mut c, 1, pdf);
			c.fill_rect(0, SIDE_Y as i32, 740, 240, 255);
			let before = c.pixels.to_vec();
			side.draw(false);
			side.swap(c.pixels);
			assert_ne!(
				c.pixels[(SIDE_Y + 20) * WIDTH + SIDE_X + 89],
				before[(SIDE_Y + 20) * WIDTH + SIDE_X + 89]
			);
			assert_eq!(c.pixels[(SIDE_Y + 20) * WIDTH + SIDE_X - 1], 255);
			side.swap(c.pixels);
			assert_eq!(c.pixels, before);
		}
		writing_header(&mut c, 1, false);
		side.draw(false);
		side.swap(c.pixels);
		if let Ok(dir) = std::env::var("ZM_RENDER") {
			for menu in [false, true] {
				if menu {
					super::super::workspace::Shell::new().tools(&mut c);
				}
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/side{menu}.pgm"), out).unwrap();
			}
		}
	}
	#[test]
	fn paper_preserves_blank_writing_area() {
		let mut c = canvas();
		paper(&mut c, &info());
		assert!(c.pixels[..184 * WIDTH].contains(&255));
		assert!(c.pixels[184 * WIDTH..].iter().all(|&v| v == 0));
	}
	#[test]
	fn the_logo_has_its_mark_and_its_name() {
		let mut canvas = canvas();

		logo(&mut canvas);

		assert_eq!(canvas.ink_at(810, 620), 255);
		assert!(canvas.pixels[940 * WIDTH..1050 * WIDTH].contains(&255));
		assert!(canvas.pixels[..340 * WIDTH].iter().all(|&p| p == 0));
	}

	#[test]
	fn home_reports_battery_and_uptime_without_changing_content() {
		let mut c = canvas();
		let mut sample = info();
		draw(&mut c, Page::Home, &sample);
		assert_eq!(c.ink_at(330, 310), 255);
		let before = c.pixels.to_vec();
		sample.charge_percent = None;
		sample.slot = "A";
		sample.uptime_s += 60;
		draw(&mut c, Page::Home, &sample);
		assert_ne!(&before[..160 * WIDTH], &c.pixels[..160 * WIDTH]);
		assert_eq!(
			&before[800 * WIDTH..1440 * WIDTH],
			&c.pixels[800 * WIDTH..1440 * WIDTH]
		);
		assert_ne!(
			&before[390 * WIDTH..540 * WIDTH],
			&c.pixels[390 * WIDTH..540 * WIDTH]
		);
	}

	fn info() -> Info<'static> {
		Info {
			charge_percent: Some(87),
			voltage_mv: 8123,
			uptime_s: 3725,
			slot: "B",
			version: env!("CARGO_PKG_VERSION"),
		}
	}

	#[test]
	fn preview() {
		let mut c = canvas();
		let mut history = vec![0; encode::HISTORY];
		let mut frame = vec![0; encode::WORDS];
		for (name, page) in [
			("logo", Page::Logo),
			("home", Page::Home),
			("reader", Page::Reader),
			("day", Page::Day),
			("settings", Page::Settings),
			("display", Page::Settings),
			("clock", Page::Settings),
			("access", Page::Settings),
			("about", Page::Settings),
			("saved", Page::Wireless),
			("profile", Page::Wireless),
			("bluetooth", Page::Wireless),
			("paper", Page::Home),
			("palette", Page::Home),
			("writing", Page::Settings),
			("tools", Page::Settings),
			("power", Page::Settings),
			("network", Page::Wireless),
			("radio", Page::Wireless),
			("keyboard", Page::Wireless),
			("book", Page::Book),
			("notes", Page::Notes),
			("grid", Page::Grid),
		] {
			let live = super::super::desk::Live {
				utc: 1797316860,
				pen: 96,
				radio: super::super::desk::Radio {
					wifi: if name == "network" { 6 } else { 2 },
					storage: 1,
					ssh: 6,
					bt: 1,
					found_wifi: 2,
					idle_seconds: 300,
					saving: 2,
					rail: 1,
					..Default::default()
				},
			};
			draw_live(&mut c, page, &info(), live);
			if page == Page::Settings {
				use super::super::settings::Panel::*;
				match name {
					"display" => Display,
					"clock" => Clock,
					"access" => Access,
					"about" => Device,
					"writing" => Writing,
					"tools" => Tools,
					"power" => Power,
					_ => Index,
				}
				.draw(&mut c, &info(), live);
			}
			if name == "paper" {
				paper(&mut c, &info());
			}
			if name == "palette" {
				super::super::workspace::Shell::new().tools(&mut c);
			}
			if matches!(name, "saved" | "profile" | "bluetooth") {
				super::super::desk::header(&mut c, page, &info(), live);
				let mut picker = super::super::wireless::Picker::new();
				picker.open(if name == "bluetooth" { 2 } else { 3 });
				if name == "profile" {
					picker.input(200, 787, live.radio);
				}
				picker.draw(&mut c, live.radio);
			}
			if name == "keyboard" {
				c.clear();
				super::super::desk::header(&mut c, page, &info(), live);
				let mut picker = super::super::wireless::Picker::new();
				picker.input(200, 787, live.radio);
				for _ in 0..10 {
					picker.input(125, 980, live.radio);
				}
				picker.draw(&mut c, live.radio);
			}
			assert!(encode::prepare(c.pixels, &mut history));
			encode::render(&history, None, &mut frame);
			assert!(frame[encode::PAD..].contains(&0));
			assert!(frame[encode::PAD..].contains(&encode::PAPER));
			if let Ok(dir) = std::env::var("FERRARI_PREVIEW") {
				let mut data = format!("P5\n{} {}\n255\n", WIDTH, HEIGHT).into_bytes();
				for row in frame[encode::PAD..].chunks_exact(encode::STRIDE) {
					for y in 0..2 {
						for word in row {
							for x in 0..4 {
								data.push(if word & (1 << (3 * (2 * x + y))) == 0 {
									0
								} else {
									255
								});
							}
						}
					}
				}
				std::fs::write(format!("{dir}/{name}.pgm"), data).unwrap();
			}
		}
	}

	#[test]
	fn dock_charge_zero_unknown_and_detached_are_distinct() {
		let mut data = vec![0; 480 * 100];
		let mut c = Canvas::new(&mut data, 480, 100);
		pen_charge(&mut c, -1);
		let unknown = c.pixels.to_vec();
		assert!(unknown.contains(&255));
		pen_charge(&mut c, 0);
		let zero = c.pixels.to_vec();
		assert_ne!(unknown, zero);
		pen_charge(&mut c, 100);
		assert_ne!(zero, c.pixels);
		assert!(c.pixels.contains(&255));
		pen_charge(&mut c, -2);
		assert!(c.pixels.iter().all(|v| *v == 0));
	}
}
