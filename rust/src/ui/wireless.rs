use super::{
	canvas::Canvas,
	desk::{Radio, body, button, hr, label, state},
	screens::Line,
	text::{self, BODY, LABEL},
};
use core::fmt::Write;

#[derive(Default, Copy, Clone, PartialEq, Eq)]
#[repr(C)]
pub struct Row {
	name: [u8; 32],
	rssi: i8,
	len: u8,
	auth: u8,
	channel: u8,
}
impl Row {
	fn name(&self) -> &str {
		core::str::from_utf8(&self.name[..(self.len as usize).min(32)])
			.ok()
			.filter(|s| !s.is_empty() && !s.chars().any(|c| c.is_control()))
			.unwrap_or("Unnamed")
	}
	fn security(&self) -> &str {
		match self.auth {
			1 => "WPA2",
			2 => "WPA2-SHA256",
			3 => "WPA3-SAE",
			4 => "OWE",
			5 => "Enterprise",
			6 => "WPA3",
			7 => "Open",
			_ => "Unknown",
		}
	}
}
#[cfg(not(test))]
unsafe extern "C" {
	fn radio_row_at(kind: i32, index: i32, row: *mut Row) -> i32;
	fn radio_join(index: i32, password: *const u8, len: i32) -> i32;
}
fn row(mode: i32, index: i32) -> Option<Row> {
	#[cfg(not(test))]
	{
		let mut r = Row::default();
		if unsafe { radio_row_at(mode, index, &mut r) } == 0 {
			return Some(r);
		}
		None
	}
	#[cfg(test)]
	{
		if index > 1 {
			return None;
		}
		let mut r = Row {
			len: 6,
			rssi: -55,
			auth: if index == 0 { 3 } else { 4 },
			channel: 6,
			..Row::default()
		};
		r.name[..6].copy_from_slice(if mode == 2 {
			b"Keypad"
		} else if index == 0 {
			b"Sample"
		} else {
			b"Studio"
		});
		Some(r)
	}
}
#[repr(C)]
#[derive(Default)]
struct Connection {
	current: Row,
	ip: [u8; 4],
	mask: [u8; 4],
	gateway: [u8; 4],
	mac: [u8; 6],
	bssid: [u8; 6],
	active: i32,
	error: i32,
}
fn info() -> Connection {
	#[cfg(not(test))]
	{
		unsafe extern "C" {
			fn network_info(out: *mut Connection) -> i32;
		}
		let mut c = Connection::default();
		unsafe {
			network_info(&mut c);
		}
		c
	}
	#[cfg(test)]
	{
		Connection {
			current: row(1, 0).unwrap(),
			ip: [192, 0, 2, 18],
			gateway: [192, 0, 2, 1],
			mask: [255, 255, 255, 0],
			active: 0,
			..Default::default()
		}
	}
}
pub(super) fn connected_name() -> Line {
	let row = info().current;
	let mut out = Line::new();
	let name = row.name();
	if row.len == 0 {
		let _ = write!(out, "Network unavailable");
	} else if LABEL.width(name, 0) <= 345 {
		let _ = write!(out, "{name}");
	} else {
		let mut cut = name.len();
		while cut > 0 && LABEL.width(&name[..cut], 0) > 345 - LABEL.width("...", 0) {
			cut = name[..cut].char_indices().next_back().unwrap().0;
		}
		let _ = write!(out, "{}...", &name[..cut]);
	}
	out
}
fn address(bytes: &[u8]) -> Line {
	let mut s = Line::new();
	if bytes.iter().all(|v| *v == 0) {
		let _ = write!(s, "--");
		return s;
	}
	for (i, b) in bytes.iter().enumerate() {
		if bytes.len() == 4 {
			let _ = write!(s, "{}{}", if i > 0 { "." } else { "" }, b);
		} else {
			let _ = write!(s, "{}{:02X}", if i > 0 { ":" } else { "" }, b);
		}
	}
	s
}
fn pair(c: &mut Canvas, y: i32, k: &str, v: &str) {
	let available = super::INNER - 2 - 60 - LABEL.width(v, 0);
	let mut end = k.len();
	while end > 0 && LABEL.width(&k[..end], 1) > available {
		end = k[..end].char_indices().last().unwrap().0;
	}
	label(c, crate::ui::EDGE, y, &k[..end]);
	if end < k.len() {
		label(c, super::EDGE + LABEL.width(&k[..end], 1), y, "...");
	}
	text::draw_right(&LABEL, c, super::RIGHT - 2, y, v, 255);
	c.fill_rect(crate::ui::EDGE, y + 36, crate::ui::INNER, 1, 255);
}
fn storage(r: Radio) -> &'static str {
	match r.storage {
		1 => "Encrypted on device",
		2 => "Saving...",
		-1 => "Storage error - session only",
		_ => "Session only",
	}
}
use super::keyboard::{self, Key};
pub struct Picker {
	profile: Option<i32>,
	confirm: bool,
	mode: i32,
	offset: i32,
	selected: Option<(i32, Row)>,
	pass: [u8; 64],
	len: usize,
	layout: usize,
	error: bool,
}
impl Picker {
	pub const fn new() -> Self {
		Self {
			profile: None,
			confirm: false,
			mode: 1,
			offset: 0,
			selected: None,
			pass: [0; 64],
			len: 0,
			layout: 0,
			error: false,
		}
	}
	pub fn open(&mut self, mode: i32) {
		self.clear();
		self.mode = mode;
		self.offset = 0;
	}
	pub fn nested(&self) -> bool {
		self.profile.is_some() || self.selected.is_some()
	}
	pub fn typing(&self) -> bool {
		self.mode == 1 && self.selected.is_some_and(|(_, s)| s.auth != 4)
	}
	pub fn clear(&mut self) {
		for v in &mut self.pass {
			unsafe {
				core::ptr::write_volatile(v, 0);
			}
		}
		self.len = 0;
		self.profile = None;
		self.confirm = false;
		self.selected = None;
		self.error = false;
		self.layout = 0;
	}
	fn submit(&mut self, index: i32) -> bool {
		#[cfg(not(test))]
		{
			unsafe { radio_join(index, self.pass.as_ptr(), self.len as i32) == 0 }
		}
		#[cfg(test)]
		{
			index == 0 && self.len >= 8
		}
	}
	pub fn input(&mut self, x: i32, y: i32, r: Radio) -> Option<i32> {
		if self.nested() && (162..330).contains(&y) && (super::EDGE..540).contains(&x) {
			self.clear();
			return None;
		}
		if !(crate::ui::EDGE..crate::ui::RIGHT).contains(&x) || y < 321 {
			return None;
		}
		if let Some((i, selected)) = self.selected {
			if (1810..=1950).contains(&y) {
				if x < 600 {
					self.clear();
					return None;
				}
				if x < 840 {
					return None;
				}
				if row(self.mode, i) != Some(selected) {
					self.clear();
					self.error = true;
					return None;
				}
				if self.mode == 2 {
					self.clear();
					return Some(100 + i);
				}
				if (selected.auth == 4 || self.len >= 8) && self.submit(i) {
					self.clear()
				} else {
					self.error = true
				}
			} else if self.mode == 1 && selected.auth != 4 {
				self.error = false;
				match keyboard::hit(self.layout, x, y) {
					Some(Key::Char(v)) if self.len < 63 => {
						self.pass[self.len] = v;
						self.len += 1;
						if self.layout == 1 && v.is_ascii_uppercase() {
							self.layout = 0;
						}
					}
					Some(Key::Shift) => self.layout = if self.layout == 1 { 0 } else { 1 },
					Some(Key::Symbols) => self.layout = if self.layout == 2 { 0 } else { 2 },
					Some(Key::Back) if self.len > 0 => {
						self.len -= 1;
						self.pass[self.len] = 0;
					}
					_ => {}
				}
			}
			return None;
		}
		self.error = false;
		if self.mode == 3 {
			if let Some(i) = self.profile {
				if self.confirm {
					self.confirm = false;
					if (1240..1352).contains(&y) && (866..1406).contains(&x) {
						self.open(3);
						return Some(40 + i);
					}
					return None;
				}
				match y {
					1000..=1120 if !self.confirm => return Some(30 + i),
					1250..=1370 if !self.confirm => {
						self.open(1);
						return Some(20 + i);
					}
					1500..=1620 if (500..1120).contains(&x) => self.confirm = true,
					_ => {}
				}
				return None;
			}
			if (733..=1802).contains(&y) {
				let i = (y - 733) / 133;
				if i < 8 && row(3, i).is_some() {
					self.profile = Some(i);
				}
				return None;
			}
		}
		let n = if self.mode == 1 {
			r.found_wifi
		} else {
			r.found_bt
		} as i32;
		if (352..=487).contains(&y) {
			self.open(1 + (x - super::EDGE) / (super::INNER / 4));
			if self.mode == 4 {
				self.open(1);
				return Some(-1);
			}
			return None;
		}
		if self.mode == 1 && r.wifi >= 4 {
			return match y {
				1600..=1720 => Some(11),
				1760..=1880 => Some(3),
				1920..=2050 => Some(17),
				_ => None,
			};
		}
		match y {
			509..=641 if self.mode != 3 => {
				self.offset = 0;
				if self.mode == 2 && x >= 1080 && r.ssh != 0 {
					return None;
				}
				return Some(self.mode + if x >= 1080 { 2 } else { 0 });
			}
			733..=1802 if r.scan_only == 0 => {
				let i = self.offset + (y - 733) / 107;
				if i < n
					&& (if self.mode == 1 { r.wifi } else { r.bt }) == 2
					&& let Some(s) = row(self.mode, i)
				{
					if self.mode == 2 || (s.len > 0 && matches!(s.auth, 1..=4 | 6)) {
						self.selected = Some((i, s));
					} else {
						self.error = true
					}
				}
			}
			1815..=1940 => {
				if x < 490 {
					self.offset = (self.offset - 10).max(0)
				} else if x > 1130 && self.offset + 10 < n {
					self.offset += 10
				}
			}
			1950..=2110 if self.mode == 1 && x < 955 && r.wifi != 0 => {
				let n = match r.idle_seconds {
					60 => 1,
					300 => 2,
					_ => 0,
				};
				#[cfg(not(test))]
				{
					super::settings::set(super::settings::TIMEOUT, n);
					super::settings::save();
				}
				return Some([5, 6, 9][n]);
			}
			_ => {}
		}
		None
	}
	pub fn draw(&self, c: &mut Canvas, r: Radio) {
		if self.nested() {
			super::workspace::clear(c, 0, 162, 1620, 168);
			body(
				c,
				crate::ui::EDGE,
				265,
				if self.profile.is_some() {
					"<  Saved networks"
				} else if self.mode == 2 {
					"<  Bluetooth"
				} else {
					"<  Wi-Fi"
				},
			);
		}
		if let Some((_, s)) = self.selected {
			body(c, crate::ui::EDGE, 502, s.name());
			label(
				c,
				crate::ui::EDGE,
				599,
				if self.mode == 1 {
					s.security()
				} else {
					"Bluetooth LE keyboard"
				},
			);
			if self.mode == 1 {
				label(
					c,
					crate::ui::EDGE,
					1710,
					if r.storage > 0 {
						"Save and auto-connect after DHCP"
					} else {
						"Profile available for this session only"
					},
				);
			}
			if self.mode == 1 && s.auth != 4 {
				body(c, crate::ui::EDGE, 745, "Password");
				let mut count = Line::new();
				let _ = write!(count, "{} / 63", self.len);
				text::draw_right(&LABEL, c, super::RIGHT - 2, 745, count.as_str(), 255);
				super::dialog::field(c, crate::ui::EDGE, 778, crate::ui::INNER, 108);
				for i in 0..self.len {
					c.fill_rect(115 + i as i32 * 22, 826, 12, 12, 255);
				}
				keyboard::draw(c, self.layout);
			}
			if self.error {
				label(
					c,
					crate::ui::EDGE,
					1761,
					if self.len < 8 && s.auth != 4 {
						"At least 8 characters"
					} else {
						"Check network status and try again"
					},
				);
			}
			button(c, crate::ui::EDGE, 1820, 486, "Cancel");
			super::dialog::primary(c, 840, 1820, 690, "Connect");
			return;
		}
		if self.mode == 3
			&& let Some(i) = self.profile
		{
			body(c, crate::ui::EDGE, 445, "Network profile");
			if let Some(s) = row(3, i) {
				body(c, crate::ui::EDGE, 700, s.name());
				pair(c, 835, "Security", s.security());
				button(
					c,
					crate::ui::EDGE,
					1000,
					crate::ui::INNER,
					if s.channel != 0 {
						"Auto-connect   On"
					} else {
						"Auto-connect   Off"
					},
				);
				super::dialog::primary(c, crate::ui::EDGE, 1250, crate::ui::INNER, "Connect");
				if !self.confirm {
					button(c, crate::ui::EDGE, 1500, crate::ui::INNER, "Forget network");
				}
				if self.confirm {
					super::dialog::surface(c, 145, 923, 1330, 500);
					body(c, 214, 1030, "Forget this network?");
					label(c, 214, 1114, "Forgetting an active network disconnects it.");
					super::dialog::primary(c, 214, 1240, 540, "Cancel");
					button(c, 866, 1240, 540, "Forget network");
				}
			}
			return;
		}
		for (i, s) in ["Wi-Fi", "Bluetooth", "Saved", "Settings"]
			.iter()
			.enumerate()
		{
			let x = super::EDGE + i as i32 * (super::INNER / 4);
			text::draw_centered(&BODY, c, x + super::INNER / 8, 443, s, -1, 255);
			if self.mode == i as i32 + 1 {
				c.fill_rect(x, 475, super::INNER / 4, 7, 255);
			}
		}
		if self.mode == 3 {
			label(c, crate::ui::EDGE, 623, "NETWORK PROFILES");
			text::draw_right(&LABEL, c, super::RIGHT - 2, 623, storage(r), 255);
			hr(c, 733);
			let mut count = 0;
			let active = info().active;
			for i in 0..8 {
				if let Some(s) = row(3, i) {
					count += 1;
					let y = 815 + i * 133;
					pair(
						c,
						y,
						s.name(),
						if active == i && r.wifi == 6 {
							"Connected"
						} else if s.channel != 0 {
							"Auto"
						} else {
							"Manual"
						},
					);
				}
			}
			if count == 0 {
				body(c, crate::ui::EDGE, 914, "No saved networks");
				label(
					c,
					crate::ui::EDGE,
					1010,
					"Connect to a network to save it here.",
				);
			}
			label(
				c,
				crate::ui::EDGE,
				1920,
				"Select a network to connect or change its settings.",
			);
			return;
		}
		if self.mode == 1 && r.wifi >= 4 {
			let d = info();
			let s = d.current;
			body(
				c,
				crate::ui::EDGE,
				610,
				if s.len > 0 { s.name() } else { "Wi-Fi" },
			);
			label(
				c,
				crate::ui::EDGE,
				686,
				match r.wifi {
					4 => "Connecting",
					5 => "Waiting for DHCP",
					_ => "Connected",
				},
			);
			hr(c, 733);
			let mut signal = Line::new();
			let _ = write!(signal, "{} dBm    /    Channel {}", s.rssi, s.channel);
			pair(c, 812, "Security", s.security());
			pair(
				c,
				910,
				"Signal",
				if s.channel == 0 {
					"--"
				} else {
					signal.as_str()
				},
			);
			pair(c, 1008, "IPv4 via DHCP", address(&d.ip).as_str());
			pair(c, 1106, "Subnet mask", address(&d.mask).as_str());
			pair(c, 1204, "Gateway", address(&d.gateway).as_str());
			pair(c, 1302, "Device MAC", address(&d.mac).as_str());
			pair(c, 1400, "Access point", address(&d.bssid).as_str());
			pair(
				c,
				1498,
				"Profile",
				if d.error == -28 {
					"Profile limit reached"
				} else if d.active < 0 {
					"Not saved"
				} else {
					storage(r)
				},
			);
			button(c, crate::ui::EDGE, 1600, crate::ui::INNER, "Disconnect");
			button(c, crate::ui::EDGE, 1760, crate::ui::INNER, "Turn off Wi-Fi");
			button(
				c,
				crate::ui::EDGE,
				1920,
				crate::ui::INNER,
				if r.saving == 2 {
					"Power saving   On"
				} else {
					"Power saving   Off"
				},
			);
			if d.error != 0 {
				label(
					c,
					crate::ui::EDGE,
					2110,
					"Request failed. Check connection settings.",
				);
			}
			return;
		}
		let (status, n) = if self.mode == 1 {
			(r.wifi, r.found_wifi)
		} else {
			(r.bt, r.found_bt)
		};
		if status != 0 {
			button(c, crate::ui::EDGE, 522, 740, "Scan");
			if self.mode == 2 && r.ssh != 0 {
				label(c, 910, 588, "Required for SSH");
			} else {
				button(c, 1080, 522, 450, "Turn off");
			}
		}
		let mut summary = Line::new();
		let description = match (self.mode, status) {
			(1, 2) if info().error == -2 => "Network not in range",
			(1, 5) => "Waiting for DHCP",
			(1, -1001) => "Password rejected",
			(1, -1002) => "DHCP timed out",
			_ => state(status),
		};
		let _ = write!(summary, "{}", description);
		if status < 0 {
			let _ = write!(summary, " ({})", status);
		} else if status >= 2 {
			let _ = write!(summary, "   /   Found {}", n);
		}
		label(c, crate::ui::EDGE, 702, summary.as_str());
		if r.scan_only != 0 {
			label(c, 1100, 702, "Scan only");
		} else if r.code > 0 && !cfg!(feature = "ui-audit") {
			let mut t = Line::new();
			let _ = write!(t, "PIN {:06}", r.code - 1);
			body(c, 997, 705, t.as_str());
		}
		hr(c, 733);
		for j in 0..10 {
			let i = self.offset + j;
			if i >= n as i32 {
				break;
			}
			if let Some(s) = row(self.mode, i) {
				let y = 801 + j * 107;
				let mut name = Line::new();
				let mut visible = s.name();
				while LABEL.width(visible, 0) > 850 {
					if let Some((at, _)) = visible.char_indices().next_back() {
						visible = &visible[..at];
					} else {
						break;
					}
				}
				let suffix = if visible == s.name() { "" } else { "..." };
				let _ = write!(name, "{:02}   {}{}", i + 1, visible, suffix);
				label(c, crate::ui::EDGE, y, name.as_str());
				if self.mode == 1 {
					text::draw_right(&LABEL, c, 1310, y, s.security(), 255);
				}
				let mut signal = Line::new();
				let _ = write!(signal, "{} dBm", s.rssi);
				text::draw_right(&LABEL, c, super::RIGHT - 2, y, signal.as_str(), 255);
				c.fill_rect(crate::ui::EDGE, y + 38, crate::ui::INNER, 1, 255);
			}
		}
		if self.offset > 0 {
			button(c, crate::ui::EDGE, 1823, 391, "Previous");
		}
		if self.offset + 10 < n as i32 {
			button(c, 1140, 1823, 390, "Next");
		}
		if self.error {
			label(c, 510, 1897, "Unsupported mode");
		}
		if self.mode == 1 && status != 0 {
			button(
				c,
				crate::ui::EDGE,
				1965,
				865,
				match r.idle_seconds {
					60 => "Idle timeout   1 min",
					300 => "Idle timeout   5 min",
					_ => "Idle timeout   Never",
				},
			);
			label(
				c,
				1020,
				2031,
				match (r.rail, r.saving) {
					(1, 2) => "Power saving",
					(1, _) => "Radio on",
					(0, _) => "Radio off",
					_ => "Power error",
				},
			);
		} else if self.mode == 2 {
			let mut b = Line::new();
			let _ = write!(b, "File in memory   {} bytes", r.bytes);
			label(c, crate::ui::EDGE, 2040, b.as_str());
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn scan_only_and_timer() {
		let mut p = Picker::new();
		let mut r = Radio {
			wifi: 2,
			found_wifi: 2,
			scan_only: 1,
			idle_seconds: 300,
			..Radio::default()
		};
		assert_eq!(p.input(110, 790, r), None);
		assert!(p.selected.is_none());
		assert_eq!(p.input(210, 2010, r), Some(9));
		r.idle_seconds = 0;
		assert_eq!(p.input(210, 2010, r), Some(5));
		r.idle_seconds = 60;
		assert_eq!(p.input(210, 2010, r), Some(6));
	}
	#[test]
	fn shifted_sequence_and_delete() {
		let mut p = Picker::new();
		let r = Radio {
			wifi: 2,
			found_wifi: 2,
			..Default::default()
		};
		p.input(125, 785, r);
		assert!(p.typing());
		for (x, y) in [
			(150, 1420),
			(140, 1120),
			(180, 1280),
			(180, 1580),
			(140, 1000),
			(800, 1570),
			(1450, 1410),
		] {
			p.input(x, y, r);
		}
		assert_eq!(&p.pass[..p.len], b"Qa!");
		assert_eq!(p.pass[p.len], 0);
		p.input(1100, 1870, r);
		assert!(p.error && p.typing());
		p.clear();
		assert_eq!(p.pass, [0; 64]);
	}
	#[test]
	fn masked_entry() {
		let mut p = Picker::new();
		let r = Radio {
			wifi: 2,
			found_wifi: 2,
			..Radio::default()
		};
		assert_eq!(p.input(110, 560, r), Some(1));
		p.input(200, 787, r);
		assert!(p.selected.is_some());
		for _ in 0..90 {
			p.input(120, 1030, r);
		}
		assert_eq!(p.len, 63);
		p.input(200, 1877, r);
		assert_eq!(p.pass, [0; 64]);
		assert!(p.selected.is_none());
		p.input(620, 400, r);
		assert_eq!(p.input(171, 543, r), Some(2));
	}
}
#[cfg(test)]
mod profile_tests {
	use super::*;
	#[test]
	fn actions() {
		let mut p = Picker::new();
		let r = Radio {
			wifi: 6,
			..Default::default()
		};
		assert_eq!(p.input(200, 1640, r), Some(11));
		assert_eq!(p.input(200, 1800, r), Some(3));
		assert_eq!(p.input(200, 1980, r), Some(17));
		p.input(940, 410, r);
		p.input(500, 772, r);
		assert!(p.nested());
		p.input(120, 250, r);
		assert!(!p.nested());
		assert_eq!(p.mode, 3);
		p.input(500, 772, r);
		assert_eq!(p.input(300, 1060, r), Some(30));
		assert_eq!(p.input(300, 1540, r), None);
		assert!(!p.confirm);
		assert_eq!(p.input(800, 1540, r), None);
		assert!(p.confirm);
		assert_eq!(p.input(800, 1540, r), None);
		assert!(!p.confirm);
		p.input(800, 1540, r);
		assert_eq!(p.input(400, 1290, r), None);
		assert!(!p.confirm);
		p.input(800, 1540, r);
		assert_eq!(p.input(1100, 1290, r), Some(40));
		assert_eq!(p.input(1280, 410, r), Some(-1));
		assert_eq!(address(&[192, 0, 2, 1]).as_str(), "192.0.2.1");
	}
}

impl Picker {
	pub(crate) fn layout(&self) -> super::layout::View {
		use super::layout::View::*;
		if self.confirm {
			Forget
		} else if self.typing() {
			Password
		} else if self.profile.is_some() {
			Profile
		} else if self.mode == 2 {
			Bluetooth
		} else {
			Wifi
		}
	}
}
