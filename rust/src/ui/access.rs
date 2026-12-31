//! Commands are issued only from the tablet. Remote injection is blocked by Display.
use super::{
	canvas::Canvas,
	desk::{Live, body, label},
	dialog::action,
	keyboard::{self, Key},
	settings::Panel,
	touch,
};
use core::fmt::Write;
#[cfg(not(test))]
unsafe extern "C" {
	fn access_local() -> i32;
	fn access_view(v: *mut i32, user: *mut u8, fp: *mut u8, waiting: *mut u8) -> i32;
	fn access_change(op: i32, id: i32, value: *const u8) -> i32;
}
struct Info {
	v: [i32; 7],
	user: [u8; 24],
	fp: [u8; 44],
	pending: [u8; 44],
}
fn string(a: &[u8]) -> &str {
	core::str::from_utf8(a.split(|b| *b == 0).next().unwrap_or_default()).unwrap_or_default()
}
fn info() -> Info {
	#[allow(unused_mut)]
	let mut a = Info {
		v: [0; 7],
		user: [0; 24],
		fp: [0; 44],
		pending: [0; 44],
	};
	#[cfg(not(test))]
	unsafe {
		access_view(
			a.v.as_mut_ptr(),
			a.user.as_mut_ptr(),
			a.fp.as_mut_ptr(),
			a.pending.as_mut_ptr(),
		);
	}
	a
}
#[cfg(not(test))]
pub fn prompt(seen: &mut i32) -> Option<Panel> {
	let id = unsafe { access_local() };
	if id == 0 || id == *seen {
		return None;
	}
	*seen = id;
	let a = info();
	if a.v[3] != id || a.pending[0] == 0 {
		return None;
	}
	Some(Panel::EditAccess(Edit {
		op: 1,
		id,
		text: [0; 24],
		layout: 0,
		error: false,
		fp: a.pending,
	}))
}
pub fn has_key() -> bool {
	let a = info();
	a.fp[0] != 0 || a.v[6] != 0 && a.v[2] == 0
}
pub fn draw(c: &mut Canvas, l: Live) {
	let a = info();
	let mut port = super::screens::Line::new();
	let _ = write!(port, "Port  {}", a.v[0]);
	label(
		c,
		48,
		834,
		match l.radio.ssh {
			_ if a.v[6] == 0 && a.fp[0] == 0 => "No trusted computers",
			6 => "Listening",
			7 if !has_key() => "No active public key",
			7 => "Stopped",
			-1 => "Server error",
			_ => "Starting",
		},
	);
	if has_key() { label(c, 830, 834, "Key only   /   Host key per boot"); }
	body(c, 48, 969, string(&a.user));
	body(c, 830, 969, port.as_str());
	action(c, 30, 1010, 735, "Edit user", false);
	action(c, 815, 1010, 735, "Edit port", false);
	action(
		c,
		30,
		1140,
		735,
		if a.v[1] == 1 {
			"USB only"
		} else {
			"USB + Wi-Fi"
		},
		false,
	);
	action(
		c,
		815,
		1140,
		735,
		if touch::web(0, &mut [0; 64]) > 0 {
			"Turn Web off"
		} else {
			"Turn Web on"
		},
		false,
	);
	label(
		c,
		48,
		1320,
		"USB   169.254.11.99     /     Wi-Fi address in network details",
	);
	if a.v[6] != 0 {
		action(
			c,
			30,
			1360,
			735,
			if a.v[2] == 0 {
				"Pause original access"
			} else {
				"Restore original access"
			},
			false,
		)
	}
	if a.fp[0] != 0 {
		action(c, 815, 1360, 735, "Revoke access", false);
		label(c, 48, 1540, "Computer ID   /   SHA256");
		label(c, 48, 1605, string(&a.fp));
	} else {
		label(c, 48, 1550, "Connect by USB and open ZMarkable Installer on your Mac.");
		label(c, 48, 1620, "Choose ... > Manage access and approve the request here.");
	}
	if a.pending[0] != 0 {
		action(c, 30, 1700, 1560, "Review incoming key", true);
	} else if has_key() {
		label(
			c,
			48,
			1770,
			"RSA   /   2048 or 3072 bits. Keep private keys on your computer.",
		)
	}
	label(
		c,
		48,
		1930,
		if a.v[5] != 0 {
			"Applying..."
		} else if a.v[4] != 0 {
			"Could not apply. Check server status and port."
		} else {
			"Changing SSH settings disconnects current SSH sessions."
		},
	);
}
pub fn tap(x: i32, y: i32) -> Panel {
	let a = info();
	let right = x >= 810;
	let op = match y {
		1010..1116 => {
			if right {
				5
			} else {
				4
			}
		}
		1140..1246 if right => {
			touch::web(1, &mut [0; 64]);
			return Panel::Access;
		}
		1140..1246 => 6,
		1360..1466 if right && a.fp[0] != 0 => 3,
		1360..1466 if !right && a.v[6] != 0 => 7,
		1700..1806 if a.pending[0] != 0 => 1,
		_ => return Panel::Access,
	};
	let mut f = Edit {
		op,
		id: a.v[3],
		text: [0; 24],
		layout: 0,
		error: false,
		fp: a.pending,
	};
	if op == 4 {
		f.text = a.user;
	}
	if op == 5 {
		let mut p = super::screens::Line::new();
		let _ = write!(p, "{}", a.v[0]);
		f.text[..p.as_str().len()].copy_from_slice(p.as_str().as_bytes());
	}
	Panel::EditAccess(f)
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Edit {
	op: i32,
	id: i32,
	text: [u8; 24],
	layout: usize,
	error: bool,
	fp: [u8; 44],
}
impl Edit {
	pub fn draw(self, c: &mut Canvas) {
		let a = info();
		label(
			c,
			32,
			685,
			match self.op {
				1 => "Check that the key ID below matches your computer.",
				3 => "Remove this public key and disconnect SSH sessions?",
				4 => "User name   /   Letters, digits, hyphen or underscore",
				5 => "Port   /   1 to 65535, except Web port 8443",
				6 if a.v[1] == 0 => "Allow SSH only over USB?",
				6 => "Allow SSH over USB and Wi-Fi?",
				_ if a.v[2] == 0 => "Pause access for the key chosen during initial setup?",
				_ => "Allow access for the key chosen during initial setup?",
			},
		);
		if matches!(self.op, 4 | 5) {
			super::dialog::field(c, 30, 742, 1550, 115);
			body(c, 70, 820, string(&self.text));
			keyboard::draw(c, self.layout)
		} else if self.op == 1 || self.op == 3 {
			label(
				c,
				32,
				870,
				if self.op == 1 {
					string(&self.fp)
				} else {
					string(&a.fp)
				},
			);
			if self.op == 1 {
				super::text::TITLE.draw(
					c,
					32,
					1150,
					string(&self.fp).get(..10).unwrap_or("Expired"),
					0,
					255,
				);
				body(c, 32, 1370, "Allow this computer to use SSH?");
				label(
					c,
					32,
					1490,
					"Trust only a request you started. This grants shell access.",
				);
				if a.fp[0] != 0 {
					label(c, 32, 1580, "The other computer using this slot will lose access.");
				}
			}
		}
		if self.error {
			label(
				c,
				32,
				1780,
				"Invalid value, expired offer or server busy. Go back and check.",
			)
		}
		action(
			c,
			30,
			1880,
			720,
			if self.op == 1 { "Reject" } else { "Cancel" },
			false,
		);
		action(
			c,
			840,
			1880,
			720,
			if self.op == 1 { "Trust key" } else { "Apply" },
			true,
		);
	}
	pub fn input(&mut self, x: i32, y: i32) -> bool {
		if matches!(self.op, 4 | 5)
			&& let Some(k) = keyboard::hit(self.layout, x, y)
		{
			let n = string(&self.text).len();
			match k {
				Key::Back if n > 0 => self.text[n - 1] = 0,
				Key::Char(b) if n < 23 && (self.op != 5 || b.is_ascii_digit()) => self.text[n] = b,
				Key::Shift => self.layout = if self.layout == 0 { 1 } else { 0 },
				Key::Symbols => self.layout = if self.layout == 2 { 0 } else { 2 },
				_ => {}
			}
		}
		if !(1880..1986).contains(&y) {
			return false;
		}
		let mut op = self.op;
		if x < 750 {
			if op != 1 {
				return true;
			}
			op = 2
		} else if x < 840 {
			return false;
		}
		let id = if op == 5 {
			string(&self.text).parse().unwrap_or(0)
		} else {
			self.id
		};
		#[cfg(not(test))]
		{
			self.error = unsafe { access_change(op, id, self.text.as_ptr()) } != 0;
		}
		#[cfg(test)]
		{
			let _ = (op, id);
		}
		!self.error
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn every_access_control_has_a_distinct_target() {
		let mut pixels = std::vec![0;1620*2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		for (x, y, op) in [(240, 1050, 4), (1130, 1050, 5), (240, 1185, 6)] {
			let Panel::EditAccess(mut f) = tap(x, y) else {
				panic!()
			};
			assert_eq!(f.op, op);
			f.draw(&mut c);
			assert!(f.input(300, 1920));
		}
		assert_eq!(tap(100, 1750), Panel::Access);
		draw(&mut c, Live::EMPTY);
	}
}
