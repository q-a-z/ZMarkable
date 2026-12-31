// Fictional fixtures for comparing Home layouts on the host.
use super::*;
const N: [&str; 5] = [
	"Visual Thinking",
	"Studio journal",
	"Grid systems",
	"Light studies",
	"Field notes",
];
const M: [&str; 5] = [
	"PDF    /    42 of 168",
	"Draft    /    Dotted",
	"PDF    /    8 of 54",
	"EPUB    /    73 of 90",
	"Notebook    /    5 of 12",
];
fn cover(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, k: usize) {
	outline(c, x, y, w, h);
	let r = (w.min(h) - 8) / 2;
	if k == 1 {
		for i in (18..w - 10).step_by(23) {
			for j in (20..h - 12).step_by(23) {
				c.fill_rect(x + i, y + j, 2, 2, 150)
			}
		}
		sample(c, x + w / 10, y + h / 10, 0, w / 3);
		c.swatch(x + w / 10, y + h / 10 + w / 6, w / 3, 5, 6);
		for j in 0..10 {
			let a = x + w / 5 + j * 3;
			let b = y + h * 2 / 3 - j * 3;
			path(
				c,
				a,
				b,
				&[
					(0, 0),
					(w / 4, -h / 5),
					(w / 2, -h / 6),
					(w / 4, h / 26),
					(0, 0),
				],
				2,
			);
		}
		sample(c, x + w * 6 / 10, y + h * 7 / 10, 1, w / 4);
		return;
	}
	if k == 2 {
		for i in 0..6 {
			for j in 0..7 {
				let a = w / 7;
				c.swatch(
					x + w / 14 + i * a,
					y + h / 12 + j * a,
					a - 3,
					a - 3,
					if i + j < 5 {
						4
					} else if i > j {
						5
					} else {
						1
					},
				);
			}
		}
		return;
	}
	if k == 4 {
		for j in 0..23 {
			let t = w / 30 + j * w / 50;
			outline(c, x + t, y + t, w - 2 * t, h - 2 * t)
		}
		return;
	}
	for i in -r..r {
		let s = (((r * r - i * i) as f32).sqrt()) as i32;
		let b = y + h / 2 + i;
		if k == 0 {
			c.swatch(x + w / 2 - s, b, s, 1, if i < 0 { 6 } else { 1 });
			c.swatch(x + w / 2, b, s, 1, if i < 0 { 7 } else { 4 });
			if i % 10 == 0 {
				c.swatch(x + w / 2, b, s, 3, 0)
			}
		} else {
			c.swatch(x + w / 2 - s, b, s * 2, 1, if i < r / 3 { 7 } else { 6 });
			if i % 8 == 0 {
				c.swatch(x + 3, b, w / 2 - 3, 3, 1)
			}
		}
	}
	if w > 400 && h > w {
		eyebrow(c, x + 25, y + 55, "Visual Thinking");
		label(c, x + 25, y + h - 25, "Form and perception")
	}
}
fn shortcut(c: &mut Canvas, i: usize, x: i32, y: i32) {
	match i {
		0 => pen(c, x, y - 43),
		1 => list(c, x, y - 34),
		2 => search(c, x + 20, y - 16),
		_ => {
			for dx in [0, 15, 30] {
				path(
					c,
					x + dx,
					y - 40,
					&[(0, 0), (if dx == 30 { 12 } else { 0 }, 42)],
					5,
				)
			}
		}
	}
	body(c, x + 78, y, ["New note", "Drafts", "Search", "Library"][i])
}
fn row(c: &mut Canvas, x: i32, y: i32, w: i32, k: usize) {
	cover(c, x, y, 120, 150, k);
	body(c, x + 160, y + 61, N[k]);
	label(c, x + 160, y + 125, M[k]);
	path(c, x + w - 28, y + 58, &[(0, 0), (16, 16), (0, 32)], 4)
}
fn week(c: &mut Canvas, y: i32) {
	for i in 0..7 {
		let x = 135 + i * 225;
		text::draw_centered(
			&LABEL,
			c,
			x,
			y,
			["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i as usize],
			0,
			255,
		);
		text::draw_centered(&BODY, c, x, y + 72, &format!("{}", 14 + i), 0, 255);
		if i == 3 {
			c.swatch(x - 36, y + 94, 72, 9, 6)
		}
	}
}
fn opening(c: &mut Canvas) {
	marks::draw(c, 63, 60, 88);
	crate::ui::status::draw(
		&mut Canvas::new(&mut c.pixels[12 * 1620..], 1620, 60),
		Live {
			utc: 1797503280,
			pen: 96,
			..Live::EMPTY
		},
		Some(82),
	);
}
fn tasks_today(c: &mut Canvas, x: i32, y: i32) {
	for (i, s) in ["Review sketches", "Print test sheets"].iter().enumerate() {
		let b = y + i as i32 * 104;
		outline(c, x, b - 34, 34, 34);
		body(c, x + 64, b, s)
	}
}
fn layout(c: &mut Canvas, t: i32) {
	opening(c);
	if t != 2 {
		for (i, x) in [36, 490, 909, 1310].iter().enumerate() {
			shortcut(c, i, *x, 217)
		}
		line(c, 24, 280, 1572);
	}
	if t == 0 {
		cover(c, 25, 350, 480, 600, 0);
		eyebrow(c, 598, 438, "Continue reading");
		title(c, 592, 606, N[0]);
		body(c, 598, 704, "Page 42 of 168");
		right(c, 1568, 702, "25%");
		line(c, 598, 763, 970);
		c.swatch(598, 758, 242, 11, 4);
		head(c, 598, 909, "Resume");
		path(
			c,
			890,
			889,
			&[(0, 0), (62, 0), (42, -20), (62, 0), (42, 20)],
			4,
		);
		line(c, 24, 1020, 1572);
		head(c, 24, 1130, "Recent");
		right(c, 1590, 1126, "Widgets   >");
		for (i, x) in [26, 447, 865, 1282].iter().enumerate() {
			let k = i + 1;
			cover(c, *x, 1194, 312, 390, k);
			body(c, *x, 1660, N[k]);
			label(c, *x, 1723, M[k]);
		}
		line(c, 24, 1804, 1572);
		body(c, 24, 1893, "December");
		right(c, 1590, 1890, "Planner   >");
		week(c, 1990)
	} else if t == 1 {
		for i in 0..2 {
			let x = 26 + 816 * i;
			let k = i as usize;
			eyebrow(c, x, 391, if k == 0 { "Writing" } else { "Reading" });
			cover(c, x, 448, 744, 635, if k == 0 { 1 } else { 0 });
			head(c, x, 1186, N[1 - k]);
			label(c, x, 1256, M[1 - k]);
		}
		line(c, 24, 1342, 1572);
		head(c, 24, 1460, "Recent");
		head(c, 952, 1460, "Today");
		right(c, 1590, 1456, "Planner   >");
		for j in 0..3 {
			row(c, 26, 1528 + j * 217, 806, 2 + j as usize)
		}
		tasks_today(c, 952, 1605);
		line(c, 952, 1796, 644);
		body(c, 952, 1916, "Apps");
		right(c, 1585, 1916, ">");
		body(c, 952, 2058, "Widgets");
		right(c, 1585, 2058, ">");
	} else {
		title(c, 24, 264, "Thursday, 17 December");
		right(c, 1590, 253, "Planner   >");
		week(c, 391);
		line(c, 24, 564, 1572);
		head(c, 24, 705, "Recent");
		eyebrow(c, 1110, 700, "Quick access");
		for j in 0..5 {
			row(c, 26, 795 + j * 272, 950, j as usize);
			if j < 4 {
				line(c, 189, 1003 + j * 272, 780)
			}
		}
		for j in 0..4 {
			shortcut(c, j, 1110, 875 + j as i32 * 146)
		}
		line(c, 1110, 1421, 486);
		head(c, 1110, 1545, "Tasks");
		tasks_today(c, 1110, 1670);
		line(c, 1110, 1886, 486);
		body(c, 1110, 2020, "Widgets");
		right(c, 1580, 2020, ">")
	}
}
#[test]
fn home_concepts() {
	let Ok(dir) = std::env::var("ZM_RENDER") else {
		return;
	};
	let mut pixels = vec![0; 1620 * 2160];
	for t in 0..3 {
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		c.clear();
		layout(&mut c, t);
		std::fs::write(format!("{dir}/home-{}.raw", t + 1), &pixels).unwrap();
	}
}
