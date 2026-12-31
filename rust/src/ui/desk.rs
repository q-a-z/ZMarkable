//! Shared shell, native content and stylus navigation. The only baked-in
//! pixels are the two cover illustrations and ten monochrome symbols.
use super::settings;
use super::{
	canvas::Canvas,
	marks,
	screens::{Info, Line, Page, outline, the_battery},
	shape::Point,
	text::{self, BODY, BOLD, LABEL, TITLE},
};
use core::fmt::Write;
const SHIP: &[u8; 18440] = include_bytes!("../../../assets/ship.mono");
const STUDIO: &[u8; 18440] = include_bytes!("../../../assets/studio.mono");

const TABS: [Page; 3] = [Page::Home, Page::Reader, Page::Day];
pub(super) const MONTHS: [&str; 12] = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];
const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
	pub(super) year: u32,
	pub(super) month: usize,
	pub(super) day: u32,
	pub(super) days: u32,
	pub(super) first: u32,
	pub(super) hour: u32,
	pub(super) minute: u32,
}
pub fn date(utc: u32) -> Option<Date> {
	if utc < 1_577_836_800 {
		return None;
	}
	let local = (utc as i64 + settings::zone() as i64 * 3600) as u64;
	let mut d = (local / 86400) as u32;
	let weekday = (d + 3) % 7;
	let mut year = 1970;
	loop {
		let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
		let len = 365 + leap as u32;
		if d >= len {
			year += 1;
			d -= len;
			continue;
		}
		for (month, days) in [31, 28 + leap as u32, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
			.into_iter()
			.enumerate()
		{
			if d < days {
				return Some(Date {
					year,
					month,
					day: d + 1,
					days,
					first: (weekday + 7 - d % 7) % 7,
					hour: (local / 3600 % 24) as u32,
					minute: (local / 60 % 60) as u32,
				});
			}
			d -= days;
		}
	}
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Radio {
	pub wifi: i32,
	pub bt: i32,
	pub found_wifi: u32,
	pub found_bt: u32,
	pub key: u32,
	pub bytes: u32,
	pub saving: i32,
	pub rail: i32,
	pub code: u32,
	pub idle_seconds: i32,
	pub scan_only: i32,
	pub ssh: i32,
	pub revision: u32,
	pub storage: i32,
}
#[derive(Clone, Copy, Default)]
pub struct Live {
	pub utc: u32,
	pub pen: i32,
	pub radio: Radio,
}
#[cfg(test)]
impl Live {
	pub const EMPTY: Self = Self {
		utc: 0,
		pen: -2,
		radio: Radio {
			wifi: 0,
			bt: 0,
			found_wifi: 0,
			found_bt: 0,
			key: 0,
			bytes: 0,
			saving: 0,
			rail: 0,
			code: 0,
			idle_seconds: 0,
			scan_only: 0,
			ssh: 0,
			revision: 0,
			storage: 0,
		},
	};
}
#[derive(PartialEq, Eq, Debug)]
pub enum Action {
	RadioTab(i32),
	Show(Page),
	Write,
	Select(i32, i32),
	None,
}
#[cfg(test)]
pub fn tap(page: Page, x: i32, y: i32) -> Action {
	use Action::*;
	use Page::*;
	if !(0..1620).contains(&x) || !(0..2160).contains(&y) {
		return None;
	}
	if y < 160 {
		return if x >= 970 {
			Show(Wireless)
		} else if x < 500 {
			Show(Home)
		} else {
			None
		};
	}
	if y < 321 {
		return Show(TABS[((x - 90) / 480).clamp(0, 2) as usize]);
	}
	if matches!(page, Wireless | Settings) {
		return Select(x, y);
	}
	if matches!(page, Notes | Grid | Book) {
		return None;
	}
	if page == Home && super::library::active() && y < 1770 {
		return Select(x, y);
	}
	if y >= 1760 {
		return match (x - 90) / 360 {
			0 => Show(Day),
			1 => Show(Reader),
			2 => Show(Settings),
			_ => Write,
		};
	}
	if super::library::active() && matches!(page, Home | Reader) {
		return if y >= 620 && y < 766 && x >= 1110 {
			Write
		} else {
			Select(x, y)
		};
	}
	if super::library::active() && page == Day && (965..=1660).contains(&y) {
		return if x < 810 { Show(Reader) } else { Write };
	}
	match page {
		Home => match y {
			620..=764 if x >= 1110 => Write,
			800..=1009 => Show(Book),
			1010..=1219 => Show(Notes),
			1220..=1429 => Show(Grid),
			1430..=1639 => Write,
			_ => None,
		},
		Reader => match y {
			340..=1000 => Show(Book),
			1190..=1339 if x > 1290 => Write,
			1340..=1519 => Show(Notes),
			1520..=1699 => Show(Grid),
			_ => None,
		},
		Day if (965..=1660).contains(&y) => {
			if x < 810 {
				Show(Book)
			} else {
				Write
			}
		}
		_ => None,
	}
}
fn mono(c: &mut Canvas, x: i32, y: i32, w: usize, bytes: &[u8]) {
	for (i, &b) in bytes.iter().enumerate() {
		if b != 0 {
			for bit in 0..8 {
				if b & (1 << bit) != 0 {
					c.ink(x + ((i * 8 + bit) % w) as i32, y + (i * 8 / w) as i32, 255);
				}
			}
		}
	}
}
pub(super) fn icon(c: &mut Canvas, n: usize, x: i32, y: i32) {
	use super::solid::*;
	match n {
		0 => BOOK,
		1 => NOTE,
		2 => FOLDER,
		3 => CALENDAR,
		5 => PEN,
		7 => SETTINGS,
		8 => NEW,
		_ => FILE,
	}
	.draw(c, x, y);
}
pub(super) fn hr(c: &mut Canvas, y: i32) {
	c.fill_rect(super::EDGE, y, super::INNER, 3, 255)
}
pub(crate) fn label(c: &mut Canvas, x: i32, y: i32, s: &str) {
	LABEL.draw(c, x, y, s, 1, 255);
}
pub(crate) fn body(c: &mut Canvas, x: i32, y: i32, s: &str) {
	BODY.draw(c, x, y, s, -1, 255);
}
fn bold(c: &mut Canvas, x: i32, y: i32, s: &str) {
	BOLD.draw(c, x, y, s, -1, 255);
}
pub(super) fn button(c: &mut Canvas, x: i32, y: i32, w: i32, s: &str) {
	super::dialog::action(c, x, y, w, s, false);
}
pub(crate) fn header(c: &mut Canvas, page: Page, info: &Info, l: Live) {
	c.clear();
	marks::draw(c, 125, 89, 70);
	body(c, 186, 106, marks::NAME);
	let mut t = Line::new();
	if l.pen >= 0 && l.pen <= 100 {
		let _ = write!(t, "Pen {}%", l.pen);
	} else if l.pen == -1 {
		let _ = write!(t, "Pen --");
	}
	if settings::get(settings::PEN_LEVEL) == 0 {
		label(c, 670, 102, t.as_str());
	}
	let wifi = if l.radio.wifi >= 2 {
		"Wi-Fi"
	} else {
		"Wi-Fi –"
	};
	let bt = if l.radio.bt >= 2 { "BT" } else { "BT –" };
	label(c, 985, 102, wifi);
	label(c, 1135, 102, bt);
	let mut v = Line::new();
	if let Some(n) = info.charge_percent {
		let _ = write!(v, "{}%", n);
		the_battery(c, Point::new(1457., 75.), n);
	} else {
		let _ = write!(v, "--");
	}
	if settings::get(settings::BATTERY) == 0 {
		text::draw_right(&BODY, c, 1429, 106, v.as_str(), 255);
	}
	hr(c, 158);
	for (i, s) in ["Library", "Reading", "Today"].iter().enumerate() {
		let x = 330 + 480 * i as i32;
		if TABS[i] == page {
			text::draw_centered(&BOLD, c, x, 255, s, -1, 255);
			c.fill_rect(x - 175, 303, 350, 11, 255);
		} else {
			text::draw_centered(&BODY, c, x, 255, s, -1, 255);
		}
	}
	hr(c, 313);
}
pub(super) fn dashboard(c: &mut Canvas, info: &Info, date: Option<Date>, y: i32) {
	let mut a = Line::new();
	let mut b = Line::new();
	let mut u = Line::new();
	if let Some(d) = date {
		let _ = write!(a, "{} {}", d.day, MONTHS[d.month]);
		settings::clock(&mut b, d.hour, d.minute);
	} else {
		let _ = write!(a, "No date");
		let _ = write!(b, "--:--");
	}
	let _ = write!(
		u,
		"{:02}:{:02}",
		info.uptime_s / 3600,
		info.uptime_s / 60 % 60
	);
	for (i, (key, value)) in [
		("DATE", a.as_str()),
		("TIME", b.as_str()),
		("UPTIME", u.as_str()),
	]
	.iter()
	.enumerate()
	{
		let x = [90, 641, 1140][i];
		if i > 0 {
			c.fill_rect(x - 58, y - 25, 2, 127, 255);
		}
		label(c, x, y, key);
		bold(c, x, y + 88, value);
	}
	hr(c, y + 165);
}
fn row(c: &mut Canvas, y: i32, n: usize, name: &str, meta: &str, tag: &str) {
	icon(c, n, 147, y);
	body(c, 245, y - 3, name);
	label(c, 246, y + 56, meta);
	text::draw_right(&LABEL, c, 1518, y + 12, tag, 255);
	c.fill_rect(90, y + 99, 1440, 2, 255);
}
pub(super) fn apps(c: &mut Canvas) {
	hr(c, 1720);
	bold(c, 88, 1827, "Quick access");
	for (i, (n, s)) in [
		(3, "Calendar"),
		(0, "Reading"),
		(7, "Settings"),
		(5, "Note"),
	]
	.into_iter()
	.enumerate()
	{
		let x = 270 + 360 * i as i32;
		icon(c, n, x, 1950);
		text::draw_centered(&LABEL, c, x, 2053, s, 0, 255);
	}
}
pub(super) fn state(n: i32) -> &'static str {
	match n {
		0 => "Unavailable",
		1 => "Off",
		2 => "Ready",
		3 => "Scanning",
		4 => "Connecting",
		5 => "Connected",
		6 => "Connected",
		_ => "Error",
	}
}
pub fn draw(c: &mut Canvas, page: Page, info: &Info, l: Live) {
	header(c, page, info, l);
	let d = date(l.utc);
	if super::library::active() && matches!(page, Page::Home | Page::Reader) {
		super::library::draw(c, page, info, l);
		return;
	}
	match page {
		Page::Home => {
			dashboard(c, info, d, 412);
			bold(c, 90, 715, "My documents");
			button(c, 1120, 629, 410, "+ Note");
			row(c, 899, 0, "The Odyssey", "Homer   /   Excerpt", "BOOK");
			row(c, 1109, 1, "Field notes", "Sample page", "NOTEBOOK");
			row(c, 1319, 1, "Dot grid", "Sample template", "NOTEBOOK");
			row(c, 1529, 5, "Scratchpad", "Cleared on restart", "NOTE");
			apps(c);
		}
		Page::Reader => {
			mono(c, 90, 424, 320, SHIP);
			label(c, 523, 472, "NOW READING");
			TITLE.draw(c, 516, 618, "The Odyssey", -3, 255);
			body(c, 520, 711, "Homer");
			button(c, 522, 780, 548, "Read excerpt");
			hr(c, 978);
			dashboard(c, info, d, 1060);
			bold(c, 90, 1314, "Notebooks");
			icon(c, 8, 1469, 1293);
			row(c, 1417, 1, "Field notes", "Sample page", "01");
			row(c, 1617, 1, "Dot grid", "Sample template", "02");
			apps(c);
		}
		Page::Day => {
			if let Some(dt) = d {
				let mut t = Line::new();
				settings::clock(&mut t, dt.hour, dt.minute);
				TITLE.draw(c, 89, 549, t.as_str(), -3, 255);
				let mut a = Line::new();
				let _ = write!(a, "{} {} {}", dt.day, MONTHS[dt.month], dt.year);
				body(c, 90, 658, a.as_str());
				let mut zone = Line::new();
				let _ = write!(zone, "UTC {:+}", settings::zone());
				label(c, 90, 758, zone.as_str());
				for (i, s) in DAYS.iter().enumerate() {
					text::draw_centered(&LABEL, c, 876 + i as i32 * 99, 428, s, 0, 255);
				}
				for n in 1..=dt.days {
					let z = dt.first + n - 1;
					let x = 876 + (z % 7) as i32 * 99;
					let y = 496 + (z / 7) as i32 * 66;
					let mut val = Line::new();
					let _ = write!(val, "{}", n);
					if n == dt.day {
						outline(c, x - 35, y - 41, 70, 60);
						c.fill_rect(x - 34, y + 13, 68, 6, 255);
					}
					text::draw_centered(&LABEL, c, x, y, val.as_str(), 0, 255);
				}
			} else {
				label(c, 90, 560, "Clock not set");
			}
			hr(c, 916);
			bold(c, 90, 1054, "Books");
			bold(c, 869, 1054, "Notebooks");
			if !super::library::active() {
				mono(c, 90, 1142, 320, SHIP);
			}
			mono(c, 869, 1142, 320, STUDIO);
			if super::library::active() {
				button(c, 90, 1170, 630, "Open reading list");
			} else {
				body(c, 450, 1212, "The Odyssey");
				label(c, 451, 1280, "Homer");
				label(c, 450, 1580, "Excerpt");
			}
			body(c, 1220, 1212, "Scratchpad");
			label(c, 1221, 1280, "In memory");
			icon(c, 5, 1260, 1540);
			c.fill_rect(810, 984, 2, 650, 255);
			apps(c);
		}
		Page::Wireless => {
			#[cfg(test)]
			super::wireless::Picker::new().draw(c, l.radio);
		}
		Page::Book => {
			label(c, 90, 496, "HOMER    /    THE ODYSSEY");
			TITLE.draw(c, 86, 677, "Book One", -3, 255);
			hr(c, 814);
			for (i, s) in [
				"Muse, tell me of the man of many ways,",
				"who wandered far after the fall of Troy.",
				"He saw the towns of many peoples,",
				"learned their ways, and suffered at sea",
				"to save his life and bring his crew home.",
			]
			.iter()
			.enumerate()
			{
				body(c, 90, 980 + i as i32 * 104, s);
			}
			label(c, 90, 1740, "English adaptation");
			hr(c, 1960);
			label(c, 90, 2056, "EXCERPT     1 / 1");
		}
		_ => {}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn calendar() {
		let d = date(1709164800).unwrap();
		assert_eq!(
			(d.year, d.month, d.day, d.days, d.first),
			(2024, 1, 29, 29, 3)
		);
		assert_eq!(date(0), None);
	}
	#[test]
	fn hit_targets() {
		for p in TABS {
			for (i, &goal) in TABS.iter().enumerate() {
				assert_eq!(tap(p, 330 + i as i32 * 480, 240), Action::Show(goal));
			}
			assert_eq!(tap(p, 1350, 1950), Action::Write);
			assert_eq!(tap(p, 1050, 91), Action::Show(Page::Wireless));
		}
		assert_eq!(tap(Page::Wireless, 300, 740), Action::Select(300, 740));
		assert_eq!(tap(Page::Wireless, 300, 1111), Action::Select(300, 1111));
		assert_eq!(tap(Page::Day, 1600, 1640), Action::Write);
	}
}
