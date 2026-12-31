//! A small monochrome strip shared by the shell and the idle ink worker.
use super::{
	canvas::Canvas,
	desk::{self, Live},
	screens::Line,
	settings, solid,
	text::{self, LABEL},
};
use core::fmt::Write;
pub const HEIGHT: usize = 60;
pub fn draw(c: &mut Canvas, l: Live, battery: Option<u8>) {
	let mut time = Line::new();
	if let Some(dt) = desk::date(l.utc) {
		settings::clock(&mut time, dt.hour, dt.minute);
		LABEL.draw(c, 215, 44, time.as_str(), 0, 255);
		let mut date = Line::new();
		let _ = write!(date, "{} {}", dt.day, &desk::MONTHS[dt.month][..3]);
		LABEL.draw(c, 435, 44, date.as_str(), 0, 255);
	}
	if settings::get(settings::PEN_LEVEL) == 0 && (-1..=100).contains(&l.pen) {
		let mut pen = Line::new();
		if l.pen < 0 {
			let _ = write!(pen, "--");
		} else {
			let _ = write!(pen, "{}%", l.pen);
		}
		solid::STYLUS.draw(c, 958, 31);
		LABEL.draw(c, 991, 44, pen.as_str(), 0, 255);
	}
	// Connecting has one arc. A complete fan means DHCP succeeded.
	let w = l.radio.wifi;
	let signal = if (2..=5).contains(&w) {
		solid::JOINING
	} else {
		solid::SIGNAL
	};
	signal.draw(c, 1173, 32);
	solid::SMALLBT.draw(c, 1275, 31);
	// A paper gap keeps the diagonal legible over a filled symbol.
	for (cx, off) in [(1173, !(2..=6).contains(&w)), (1275, l.radio.bt < 2)] {
		if off && c.width >= 1300 && c.height >= 50 {
			for i in -18..=18 {
				let p = (31 + i) as usize * c.width + (cx + i - 5) as usize;
				c.pixels[p..p + 11].fill(0);
				c.pixels[p + 3..p + 8].fill(255);
			}
		}
	}
	solid::battery(c, 1473, 18, battery);
	let mut percent = Line::new();
	if let Some(v) = battery {
		let _ = write!(percent, "{}%", v);
	} else {
		let _ = write!(percent, "--");
	}
	if settings::get(settings::BATTERY) == 0 {
		text::draw_right(&LABEL, c, 1454, 44, percent.as_str(), 255);
	}
}
