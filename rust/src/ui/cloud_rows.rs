//! Native rows. All measurements are in logical portrait pixels.
use super::{
	canvas::Canvas,
	desk::{body, date, label},
	screens::Line,
	text::{self, BODY, LABEL},
	workspace::controls,
};
use core::fmt::Write;

pub(super) fn setting(c: &mut Canvas, page: u8, i: usize, name: &str, value: &str) {
	let y = 790 + i as i32 * 125;
	c.fill_rect(crate::ui::EDGE, y, crate::ui::INNER, 2, 255);
	if page == 0 {
		controls::glyph(c, super::EDGE + 15, y + 38, i);
	}
	let x = if page == 0 {
		super::EDGE + 115
	} else {
		super::EDGE + 10
	};
	if page == 1 && i < 3 {
		label(c, x, y + 78, name);
	} else {
		body(c, x, y + 80, name);
	}
	if page == 10 {
		controls::check(c, super::RIGHT - 80, y + 42, value == "Selected");
	} else {
		let link = page != 1 || i == 4 || name == "Link with code";
		if value != ">" {
			text::draw_right(
				&LABEL,
				c,
				if link {
					super::RIGHT - 100
				} else {
					super::RIGHT - 20
				},
				y + 76,
				value,
				255,
			);
		}
		if link {
			controls::chevron(c, super::RIGHT - 40, y + 62);
		}
	}
}
pub(super) fn history(c: &mut Canvas, i: usize, v: &[i32]) {
	let y = 790 + i as i32 * 153;
	c.fill_rect(crate::ui::EDGE, y, crate::ui::INNER, 2, 255);
	let mut stamp = Line::new();
	if let Some(t) = date(v[0] as u32) {
		let _ = write!(
			stamp,
			"{:02}/{:02}  {:02}:{:02}",
			t.month + 1,
			t.day,
			t.hour,
			t.minute
		);
	} else {
		let _ = write!(stamp, "Time unavailable");
	}
	let source = if v[3] & 65536 != 0 {
		"Scheduled"
	} else {
		"Manual"
	};
	let result = if v[1] == 0 {
		"Completed"
	} else if v[1] == -17 {
		"Conflict"
	} else if v[1] == -116 {
		"Timed out"
	} else {
		"Stopped"
	};
	let mut info = Line::new();
	let _ = write!(info, "{}    /    {} documents", source, v[3] & 65535);
	if v[2] != 0 {
		let _ = write!(info, "    /    HTTP {}", v[2]);
	}
	if v[1] != 0 {
		let _ = write!(info, "    /    Error {}", v[1]);
	}
	body(c, super::EDGE + 23, y + 60, result);
	label(c, super::EDGE + 23, y + 118, info.as_str());
	text::draw_right(&LABEL, c, super::RIGHT - 20, y + 60, stamp.as_str(), 255);
}
pub(super) fn document(
	c: &mut Canvas,
	j: usize,
	title: &str,
	k: u32,
	bytes: u32,
	detail: &str,
	selection: Option<i32>,
) {
	let y = 850 + j as i32 * 160;
	c.fill_rect(crate::ui::EDGE, y, crate::ui::INNER, 2, 255);
	controls::file(c, super::EDGE + 10, y + 32, k);
	let title = if title.is_empty() { "Untitled" } else { title };
	let mut end = title.len();
	while end > 0 && BODY.width(&title[..end], -1) > 1070 {
		end = title[..end].char_indices().last().unwrap().0;
	}
	body(c, super::EDGE + 134, y + 63, &title[..end]);
	if end < title.len() {
		label(
			c,
			super::EDGE + 140 + BODY.width(&title[..end], -1),
			y + 63,
			"...",
		);
	}
	let mut sub = Line::new();
	let kind = match k {
		1 => "Folder",
		2 => "Notebook",
		3 => "PDF",
		4..=11 => super::library::kind(k),
		_ => "File",
	};
	let _ = write!(sub, "{}", kind);
	if bytes > 0 && k != 1 {
		let _ = write!(sub, "   {} KiB", bytes.div_ceil(1024));
	}
	if LABEL.width(sub.as_str(), 1) + LABEL.width(detail, 1) < 1140 {
		label(c, super::EDGE + 134, y + 122, sub.as_str());
		label(
			c,
			super::EDGE + 184 + LABEL.width(sub.as_str(), 1),
			y + 122,
			detail,
		);
	} else {
		label(c, super::EDGE + 134, y + 122, detail);
	}
	if let Some(flag) = selection {
		if flag == 2 {
			c.fill_rect(super::RIGHT - 77, y + 79, 39, 4, 255);
		} else {
			controls::check(c, super::RIGHT - 80, y + 57, flag == 0);
		}
	}
}
