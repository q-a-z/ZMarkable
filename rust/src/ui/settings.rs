//! The pen event loop owns navigation. The renderer and ink engine read
//! the same small preference values; the radio worker owns credentials.
use super::{
	canvas::Canvas,
	desk::{self, Live, body, hr, label},
	screens::{Info, Line, Page},
	text::{self, BOLD, LABEL, TITLE},
};
use core::{
	fmt::Write,
	sync::atomic::{AtomicU8, Ordering::Relaxed},
};

pub const HOME: usize = 0;
pub const REFRESH: usize = 1;
pub const OFFSET: usize = 2;
pub const CLOCK: usize = 3;
pub const PEN: usize = 4;
pub const SIZE: usize = 5;
pub const ERASE: usize = 6;
pub const SNAP: usize = 7;
pub const BATTERY: usize = 8;
pub const PEN_LEVEL: usize = 9;
pub const TIMEOUT: usize = 10;
pub const ACCESS: usize = 11;
pub const SECOND: usize = 12;
pub const SHADE: usize = 13;
pub const TONES: [&str; 9] = [
	"Black", "Graphite", "Light", "Pink", "Olive", "Blue", "Cyan", "Red", "Yellow",
];
pub const SLEEP: usize = 14;
pub const FOLIO: usize = 15;
pub const SCREEN: usize = 16;
pub const TAPS: usize = 17;
pub const SWIPE: usize = 18;
pub const HISTORY: usize = 19;
pub const LAUNCHER: usize = 20;
pub const COUNT: usize = 21;
pub fn idle_minutes() -> i64 {
	[10, 1, 5, 15, 30, 60, 0][get(SLEEP)]
}
// Keep the existing 14-byte on-disk ABI and the dedicated radio/SSH bytes.
const EXT: [usize; 7] = [HOME, REFRESH, CLOCK, SIZE, ERASE, SNAP, BATTERY];
fn pack(a: [u8; COUNT]) -> [u8; 14] {
	let mut bytes = core::array::from_fn(|i| a[i]);
	for (i, key) in EXT.into_iter().enumerate() {
		bytes[key] |= a[14 + i] << 4;
	}
	bytes
}
fn unpack(mut bytes: [u8; 14]) -> [u8; COUNT] {
	let mut a = DEFAULT;
	for (i, key) in EXT.into_iter().enumerate() {
		a[14 + i] = bytes[key] >> 4;
		bytes[key] &= 15;
	}
	a[..14].copy_from_slice(&bytes);
	a
}
pub const TOOLS: [&str; 9] = [
	"Ballpoint",
	"Fineliner",
	"Marker",
	"Pencil",
	"Mechanical pencil",
	"Paintbrush",
	"Highlighter",
	"Calligraphy",
	"Shader",
];
const DEFAULT: [u8; COUNT] = [0, 0, 15, 0, 0, 1, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
const LIMIT: [u8; COUNT] = [4, 2, 27, 2, 9, 3, 3, 2, 2, 2, 3, 2, 9, 9, 7, 2, 2, 2, 2, 2, 2];
static VALUES: [AtomicU8; COUNT] = [const { AtomicU8::new(0) }; COUNT];
// Tools changes the active sheet only. Even asynchronous saves from
// the radio thread serialize the Settings defaults, never this overlay.
static CURRENT: [AtomicU8; COUNT] = [const { AtomicU8::new(255) }; COUNT];
pub struct Sheet;
impl Drop for Sheet {
	fn drop(&mut self) {
		for i in [PEN, SIZE, SHADE, SECOND] {
			CURRENT[i].store(255, Relaxed);
		}
	}
}
pub fn temporary(i: usize, value: usize) {
	if matches!(i, PEN | SIZE | SHADE | SECOND) && value < LIMIT[i] as usize {
		CURRENT[i].store(value as u8, Relaxed);
	}
}
pub fn get(i: usize) -> usize {
	let active = CURRENT[i].load(Relaxed);
	if active == 255 {
		configured(i)
	} else {
		active as usize
	}
}
fn configured(i: usize) -> usize {
	(VALUES[i].load(Relaxed) + DEFAULT[i]) as usize % LIMIT[i] as usize
}
pub fn set(i: usize, n: usize) {
	if n < LIMIT[i] as usize {
		VALUES[i].store((n as u8 + LIMIT[i] - DEFAULT[i]) % LIMIT[i], Relaxed);
	}
}
pub fn zone() -> i32 {
	get(OFFSET) as i32 - 12
}
pub fn start() -> Page {
	[Page::Dashboard, Page::Home, Page::Day, Page::Apps][get(HOME)]
}
pub(super) fn clock(t: &mut Line, h: u32, m: u32) {
	if get(CLOCK) == 0 {
		let _ = write!(t, "{h:02}:{m:02}");
	} else {
		let _ = write!(
			t,
			"{}:{:02} {}",
			(h + 11) % 12 + 1,
			m,
			if h < 12 { "am" } else { "pm" }
		);
	}
}
#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn rust_idle_change(seconds: i32) {
	set(
		TIMEOUT,
		match seconds {
			60 => 0,
			300 => 1,
			_ => 2,
		},
	);
	save();
}
pub fn switch_tool() {
	let old = get(PEN);
	temporary(PEN, get(SECOND));
	temporary(SECOND, old);
}
fn first_boot_b() -> [u8; 14] {
	let mut a = DEFAULT;
	a[LAUNCHER] = 1;
	a[PEN] |= 128;
	pack(a)
}

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_first_boot_b(dst: *mut u8) {
	unsafe { dst.cast::<[u8;14]>().write(first_boot_b()) }
}

#[cfg(test)]
#[test]
fn installer_boot_choice_only_changes_launcher() {
	let mut a = profile(unpack(first_boot_b()));
	assert_eq!(a[LAUNCHER], 1);
	a[LAUNCHER] = 0;
	assert_eq!(a, DEFAULT);
}

pub fn save() {
	#[cfg(not(test))]
	unsafe {
		let mut a: [u8; COUNT] = core::array::from_fn(|i| configured(i) as u8);
		a[PEN] |= 0x80;
		let record = pack(a);
		prefs_save(record.as_ptr(), record.len());
	}
}
#[cfg(not(test))]
unsafe extern "C" {
	fn prefs_save(data: *const u8, len: usize);
}
// Older records stored last-used tools. Tag explicit defaults inside
// the unused high bit so the disk record and network profiles stay intact.
fn profile(mut a: [u8; COUNT]) -> [u8; COUNT] {
	if a[PEN] & 128 == 0 {
		for i in [PEN, SIZE, SHADE] {
			a[i] = DEFAULT[i];
		}
	} else {
		a[PEN] &= 127;
	}
	a
}
#[cfg(not(test))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_prefs_load(data: *const u8, len: usize) {
	if len == 14 {
		for (i, n) in profile(unpack(unsafe { *data.cast::<[u8; 14]>() }))
			.into_iter()
			.enumerate()
		{
			set(i, n as usize);
		}
	}
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
	Index,
	EditAccess(super::access::Edit),
	Cloud(super::cloud::Form),
	Display,
	Writing,
	Clock,
	Power,
	Access,
	Device,
	Tools,
	Alternate,
	Reading,
	Choose(usize),
}
use Panel::*;
const MENU: [(&str, &str); 9] = [
	("Wi-Fi", "Networks, connection details and profiles"),
	("Bluetooth", "Keyboards and nearby devices"),
	("Display & home", "Start page, refresh and status bar"),
	("Writing", "Tools, line weight and eraser"),
	("Date & time", "Time zone and clock format"),
	("Power", "Battery and wireless timeout"),
	("Remote access", "SSH over USB and Wi-Fi"),
	("About", "System and display information"),
	("Cloud & Sync", "Library and notebook sync"),
];
fn rows(p: Panel) -> &'static [(&'static str, usize)] {
	match p {
		Display => &[
			("Start page", HOME),
			("Page refresh", REFRESH),
			("Battery percentage", BATTERY),
			("Pen charge in header", PEN_LEVEL),
		],
		Writing => &[
			("Default tool", PEN),
			("Quick switch tool", SECOND),
			("Default width", SIZE),
			("Eraser size", ERASE),
			("Hold to straighten", SNAP),
			("Default ink", SHADE),
			("Undo and redo gestures", HISTORY),
		],
		Clock => &[("UTC offset", OFFSET), ("Time format", CLOCK)],
		Power => &[
			("Auto sleep", SLEEP),
			("Sleep with cover", FOLIO),
			("Sleep screen", SCREEN),
			("Idle Wi-Fi timeout", TIMEOUT),
			("Launcher · Default OS", LAUNCHER),
		],
		Reading => &[
			("Tap edges to turn pages", TAPS),
			("Page swipe direction", SWIPE),
		],
		Access => &[("SSH server", ACCESS)],
		_ => &[],
	}
}
fn value(i: usize, l: Live) -> &'static str {
	let n = get(i);
	match i {
		SLEEP => [
			"10 minutes (default)",
			"1 minute",
			"5 minutes",
			"15 minutes",
			"30 minutes",
			"1 hour",
			"Never",
		][n],
		LAUNCHER => ["reMarkable OS (A)", "ZMarkable (B)"][n],
		SCREEN => ["Sleep card", "Keep page visible"][n],
		SWIPE => ["Left for next", "Right for next"][n],
		TAPS => ["Off", "On"][n],
		HOME => ["Home", "Library", "Planner", "Apps"][n],
		REFRESH => ["Fast", "Full"][n],
		FOLIO | HISTORY | BATTERY | PEN_LEVEL | ACCESS => ["On", "Off"][n],
		SNAP => ["Off", "On"][n],
		CLOCK => ["24 hours", "12 hours"][n],
		PEN | SECOND => TOOLS[n],
		SIZE | ERASE => ["Thin", "Medium", "Thick"][n],
		SHADE => TONES[n],
		TIMEOUT => match l.radio.idle_seconds {
			60 => "1 minute",
			300 => "5 minutes",
			_ => "Never",
		},
		_ => "",
	}
}
fn owner(i: usize) -> Panel {
	[Display, Writing, Clock, Power, Access, Reading]
		.into_iter()
		.find(|p| rows(*p).iter().any(|r| r.1 == i))
		.unwrap_or(Index)
}
fn option(i: usize, n: usize) -> &'static str {
	match i {
		SLEEP => [
			"10 minutes (default)",
			"1 minute",
			"5 minutes",
			"15 minutes",
			"30 minutes",
			"1 hour",
			"Never",
		][n],
		LAUNCHER => ["reMarkable OS (A)", "ZMarkable (B)"][n],
		SCREEN => ["Sleep card", "Keep page visible"][n],
		SWIPE => ["Left for next", "Right for next"][n],
		TAPS => ["Off", "On"][n],
		HOME => ["Home", "Library", "Planner", "Apps"][n],
		REFRESH => ["Fast", "Full"][n],
		SIZE | ERASE => ["Thin", "Medium", "Thick"][n],
		SHADE => TONES[n],
		CLOCK => ["24 hours", "12 hours"][n],
		TIMEOUT => ["1 minute", "5 minutes", "Never"][n],
		SNAP => ["Off", "On"][n],
		_ => ["On", "Off"][n],
	}
}
fn row_value(i: usize, n: usize) -> usize {
	if i == SLEEP {
		[1, 2, 0, 3, 4, 5, 6][n]
	} else {
		n
	}
}
fn selection(i: usize, x: i32, y: i32) -> Option<usize> {
	if !(crate::ui::EDGE..crate::ui::RIGHT).contains(&x) || y < 575 {
		return None;
	}
	let n = if i == OFFSET {
		((y - 575) / 156 * 3 + (x - super::EDGE) / (super::INNER / 3)) as usize
	} else {
		((y - 575) / 156) as usize
	};
	(n < LIMIT[i] as usize).then(|| row_value(i, n))
}
pub enum Event {
	Network(i32),
	Command(i32),
	Paint,
}
impl Panel {
	pub fn tap(&mut self, x: i32, y: i32, _l: Live) -> Event {
		use Event::*;
		if !(crate::ui::EDGE..crate::ui::RIGHT).contains(&x) {
			return Paint;
		}
		if (162..330).contains(&y)
			&& x < if matches!(self, Cloud(_)) { 1000 } else { 560 }
			&& *self != Index
		{
			if let Cloud(f) = self
				&& f.nested()
			{
				f.back();
				return Paint;
			}
			*self = if matches!(*self,EditAccess(_)){Access}else if let Choose(i) = *self {
				owner(i)
			} else if matches!(*self, Tools | Alternate) {
				Writing
			} else {
				Index
			};
			return Paint;
		}
		if y < 575 {
			return Paint;
		}
		let j = (y - 575) as usize;
		match *self {
			Choose(i) => {
				if let Some(n) = selection(i, x, y) {
					set(i, n);
					save();
					*self = owner(i);
					if i == TIMEOUT {
						return Command([5, 6, 9][n]);
					}
					if i == ACCESS {
						return Command(if n == 0 { 13 } else { 15 });
					}
				}
			}
			EditAccess(ref mut f)=>{if f.input(x,y){*self=Access;}},
			Access if y < 748 && !super::access::has_key() => return Paint,
			Access if y>=748=>*self=super::access::tap(x,y),
			Cloud(ref mut f) => f.tap(x, y),
			Index => match j / 160 {
				9 => *self = Reading,
				8 => *self = Cloud(Default::default()),
				0 => return Network(1),
				1 => return Network(2),
				i if i < 8 => *self = [Display, Writing, Clock, Power, Access, Device][i - 2],
				_ => {}
			},
			Tools | Alternate => {
				if j / 156 < 9 {
					set(if *self == Tools { PEN } else { SECOND }, j / 156);
					*self = Writing;
					save();
				}
			}
			_ => {
				if let Some(&(_, i)) = rows(*self).get(j / 173) {
					if i == PEN || i == SECOND {
						*self = if i == PEN { Tools } else { Alternate };
						return Paint;
					}
					*self = Choose(i);
				}
			}
		}
		Paint
	}
	pub fn draw(self, c: &mut Canvas, info: &Info, l: Live) {
		let title = match self {
			Choose(i) => rows(owner(i))
				.iter()
				.find(|r| r.1 == i)
				.map_or("Options", |r| r.0),
			Index => "Settings",
			EditAccess(_)=>"SSH settings",
			Cloud(f) => f.title(),
			Display => "Display & home",
			Writing => "Writing",
			Clock => "Date & time",
			Power => "Power & sleep",
			Reading => "Reading",
			Access => "Remote access",
			Device => "About",
			Tools => "Writing tool",
			Alternate => "Quick switch",
		};
		if self == Index {
			TITLE.draw(c, 86, 493, title, -3, 255);
		} else {
			super::workspace::clear(c, 0, 162, 1620, 168);
			let parent = match self {
				EditAccess(_)=>"Remote access",
				Cloud(f) => f.back_title(),
				Choose(i) => match owner(i) {
					Power => "Power & sleep",
					Writing => "Writing",
					Display => "Display & home",
					Clock => "Date & time",
					Access => "Remote access",
					_ => "Reading",
				},
				Tools | Alternate => "Writing",
				_ => "Settings",
			};
			super::workspace::controls::arrow(c, crate::ui::EDGE + 2, 248);
			body(c, super::EDGE + 76, 265, parent);
			BOLD.draw(c, crate::ui::EDGE, 445, title, 0, 255);
		}
		hr(c, 575);
		if self == Index {
			for (i, (a, b)) in MENU.iter().enumerate() {
				let y = 575 + 160 * i as i32;
				body(c, super::EDGE + 6, y + 72, a);
				label(c, super::EDGE + 6, y + 132, b);
				let s = match i {
					0 => desk::state(l.radio.wifi),
					1 => desk::state(l.radio.bt),
					_ => "",
				};
				text::draw_right(&LABEL, c, 1420, y + 77, s, 255);
				super::solid::RIGHT.draw(c, 1495, y + 85);
				hr(c, y + 160);
			}
			return;
		}
		if let Choose(i) = self {
			let rows = if i == OFFSET {
				(LIMIT[i] as i32 + 2) / 3
			} else {
				LIMIT[i] as i32
			};
			super::dialog::surface(c, super::EDGE, 552, super::INNER, rows * 156 + 46);
			let current = if i == TIMEOUT {
				match l.radio.idle_seconds {
					60 => 0,
					300 => 1,
					_ => 2,
				}
			} else {
				get(i)
			};
			for n in 0..LIMIT[i] as usize {
				let cols = if i == OFFSET { 3 } else { 1 };
				let w = super::INNER / cols;
				let x = super::EDGE + (n as i32 % cols) * w;
				let y = 575 + (n as i32 / cols) * 156;
				let mut s = Line::new();
				let name = if i == OFFSET {
					let _ = write!(s, "UTC {:+}", n as i32 - 12);
					s.as_str()
				} else {
					option(i, row_value(i, n))
				};
				body(c, x + 48, y + 98, name);
				if i == SHADE && n >= 3 {
					c.swatch(x + 360, y + 40, 160, 70, n as u8 - 1);
				}
				if y + 156 < 575 + rows * 156 {
					c.fill_rect(x + 25, y + 155, w - 52, 2, 255);
				}
				if (row_value(i, n)) == current {
					c.fill_rect(x + 12, y + 18, 11, 120, 255);
					super::workspace::controls::check(c, x + w - 90, y + 55, true)
				}
			}
			return;
		}
		if let EditAccess(f)=self{f.draw(c);return;}
		if let Cloud(f) = self {
			f.draw(c);
			return;
		}
		if matches!(self, Tools | Alternate) {
			for (i, s) in TOOLS.iter().enumerate() {
				let y = 575 + i as i32 * 156;
				body(c, 104, y + 94, s);
				super::brush::preview(c, i, y + 80);
				if i == get(if self == Tools { PEN } else { SECOND }) {
					c.fill_rect(crate::ui::EDGE, y, 10, 156, 255);
				}
				hr(c, y + 156);
			}
			return;
		}
		for (j, &(s, i)) in rows(self).iter().enumerate() {
			let y = 575 + 173 * j as i32;
			body(c, super::EDGE + 10, y + 101, s);
			if i == ACCESS && !super::access::has_key() {
				text::draw_right(&BOLD, c, super::RIGHT - 10, y + 101, "Off", 255);
				hr(c, y + 173);
				continue;
			}
			let mut v = Line::new();
			if i == OFFSET {
				let _ = write!(v, "UTC {:+}", zone());
			} else {
				let _ = v.write_str(value(i, l));
			}
			text::draw_right(&BOLD, c, super::RIGHT - 80, y + 101, v.as_str(), 255);
			super::workspace::controls::chevron(c, super::RIGHT - 36, y + 86);
			hr(c, y + 173);
		}
		let mut y = 680 + 173 * rows(self).len() as i32;
		let mut detail = |s: &str, t: &str| {
			label(c, super::EDGE + 6, y, s);
			text::draw_right(&LABEL, c, super::RIGHT - 10, y, t, 255);
			y += 100;
		};
		let mut a = Line::new();
		match self {
			Power => {
				if info.voltage_mv > 0 {
					let _ = write!(a, "{} mV", info.voltage_mv);
				} else {
					let _ = a.write_str("Unknown");
				}
				detail("Battery voltage", a.as_str());
				detail(
					"Wi-Fi power saving",
					match l.radio.saving {
						2 => "Enabled",
						1 => "Disabled",
						_ => "Unknown",
					},
				);
				detail("Radio power", if l.radio.rail == 1 { "On" } else { "Off" });
				detail("Wi-Fi timeout applies when disconnected", "");
				detail("Power button", "Once to sleep · 3 times to switch OS");
			}
			Reading => {
				detail("Show or hide controls", "Tap the centre");
				detail("Page overview", "Swipe up from the bottom");
				detail("Zoom and pan", "Use two fingers");
			}
			Clock => {
				if let Some(d) = desk::date(l.utc) {
					let _ = write!(a, "{:04}-{:02}-{:02}", d.year, d.month + 1, d.day);
					detail("Local date", a.as_str());
					let mut t = Line::new();
					clock(&mut t, d.hour, d.minute);
					detail("Local time", t.as_str());
				} else {
					detail("Clock", "Not set");
				}
				detail("Fixed UTC offset", "No daylight saving adjustment");
			}
			Device => {
				let setup = super::setup::Wizard::load();
				detail("Device name", setup.name());
				detail(
					"Settings",
					match l.radio.storage {
						1 => "Encrypted on device",
						2 => "Saving...",
						-1 => "Storage error",
						_ => "Session only",
					},
				);
				detail("Version", info.version);
				detail("Platform", "Zephyr + Rust");
				detail("Processor", "i.MX 8M Mini");
				detail("Display", "1620 x 2160");
				detail("Boot slot", info.slot);
				let _ = write!(a, "{} min", info.uptime_s / 60);
				detail("Uptime", a.as_str());
			}
			Access => super::access::draw(c,l),
			Writing => {
				detail("Shortcut", "Tap Tools to see every brush");
				detail("Note and PDF", "Tools changes this session only");
			}
			Display => {
				detail("Fast", "Update changed pixels");
				detail("Full", "Clear on page changes");
			}
			_ => {}
		}
		if !rows(self).is_empty() && y < 1990 {
			label(c, crate::ui::EDGE, 2020, "Tap a setting to see all options");
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn migrate_last_used_but_keep_explicit_defaults() {
		let mut a = DEFAULT;
		a[PEN] = 5;
		a[SIZE] = 2;
		a[SHADE] = 2;
		a[OFFSET] = 19;
		let b = profile(a);
		assert_eq!((b[PEN], b[SIZE], b[SHADE], b[OFFSET]), (0, 1, 0, 19));
		let mut tagged = a;
		tagged[PEN] |= 128;
		assert_eq!(profile(tagged), a);
	}
	#[test]
	fn storage_compatibility() {
		let mut a = DEFAULT;
		a[PEN] |= 128;
		assert_eq!(unpack(pack(a)), a);
		for i in 14..COUNT {
			a[i] = LIMIT[i] - 1;
		}
		let record = pack(a);
		assert_eq!(record[ACCESS], a[ACCESS]);
		assert_eq!(record[TIMEOUT], a[TIMEOUT]);
		assert_eq!(unpack(record), a);
	}
	#[test]
	fn options() {
		for i in [
			HOME, REFRESH, OFFSET, CLOCK, SIZE, ERASE, SHADE, BATTERY, PEN_LEVEL, SNAP, TIMEOUT,
			ACCESS, SLEEP, FOLIO, SCREEN, TAPS, SWIPE, HISTORY, LAUNCHER,
		] {
			for n in 0..LIMIT[i] as i32 {
				let cols = if i == OFFSET { 3 } else { 1 };
				assert_eq!(
					selection(i, 150 + 480 * (n % cols), 630 + 156 * (n / cols)),
					Some(if i == SLEEP {
						[1, 2, 0, 3, 4, 5, 6][n as usize]
					} else {
						n as usize
					})
				);
				assert_ne!(owner(i), Index)
			}
		}
	}
	#[test]
	fn navigation() {
		let mut p = Index;
		let l = Live::EMPTY;
		assert!(matches!(p.tap(232, 650, l), Event::Network(1)));
		assert!(matches!(p.tap(232, 810, l), Event::Network(2)));
		for (j, expected) in [Display, Writing, Clock, Power, Access, Device]
			.iter()
			.enumerate()
		{
			p.tap(500, 970 + j as i32 * 160, l);
			assert_eq!(&p, expected);
			p.tap(200, 414, l);
			assert_eq!(&p, expected); // No hidden target in the old button position.
			p.tap(200, 250, l);
			assert_eq!(p, Index);
		}
		p.tap(500, 1120, l);
		p.tap(500, 623, l);
		assert_eq!(p, Tools);
		p.tap(200, 250, l);
		assert_eq!(p, Writing);
	}
}
