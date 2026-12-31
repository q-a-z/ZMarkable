use super::controls::*;
// Host-only design studies, with fictional content. Uses production font
// tables and the production Tools overlay. No device or catalog access.
use super::super::marks;
use super::*;
fn line(c: &mut Canvas, x: i32, y: i32, w: i32) {
	c.fill_rect(x, y, w, 2, 255)
}
fn right(c: &mut Canvas, x: i32, y: i32, s: &str) {
	text::draw_right(&LABEL, c, x, y, s, 255)
}
fn title(c: &mut Canvas, x: i32, y: i32, s: &str) {
	TITLE.draw(c, x, y, s, -3, 255);
}
fn eyebrow(c: &mut Canvas, x: i32, y: i32, s: &str) {
	LABEL.draw_uppercase(c, x, y, s, 4, 255);
}

fn art(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, style: usize) {
	outline(c, x, y, w, h);
	if style == 1 {
		for k in 0..17 {
			let n = k * w / 44;
			outline(c, x + n, y + n, w - 2 * n, h - 2 * n);
		}
		return;
	}
	for j in 2..w - 2 {
		let p = j * 1000 / w;
		let ridge = |s: i32| ((p - s).abs() * 5 / 11 + 160 + (p * 13 % 81) / 16).min(960);
		let top = ridge(380).min(ridge(710) + 90).min(ridge(58) + 210);
		let base = (770 - (p - 780).abs() / 4).min(590 + (p - 460).abs() / 3);
		let top = top * h / 1000;
		let base = base * h / 1000;
		c.fill_rect(x + j, y + top, 2, 2, 255);
		for r in top..h - 2 {
			if (r >= base && (style == 0 || (r + j) % 6 < 2)) || (r < base && (r + j) % 11 < 3) {
				c.ink(x + j, y + r, 255)
			}
		}
	}
	let rad = h / 12;
	for i in -rad..=rad {
		for j in -rad..=rad {
			if i * i + j * j <= rad * rad {
				c.ink(x + w * 4 / 5 + i, y + h / 6 + j, 255)
			}
		}
	}
}

fn top(c: &mut Canvas, t: usize) {
	marks::draw(c, 125, 94, 71);
	if t == 0 {
		head(c, 188, 111, "ZMarkable")
	} else {
		body(c, 188, 110, "ZMarkable")
	}
	right(
		c,
		1520,
		107,
		"Wi-Fi      Pen 96%      94%      10:26      Settings",
	);
	if t == 1 {
		line(c, 90, 158, 1440)
	}
	for (i, s) in TABS.iter().enumerate() {
		let x = [90, 340, 603, 879][i];
		if i == 0 {
			head(c, x, 270, s);
			c.fill_rect(x, 292, 158, 7, 255)
		} else {
			body(c, x, 270, s)
		}
	}
	right(c, 1520, 265, "Find      + Note      Edit");
	if t != 2 {
		line(c, 90, 326, 1440)
	}
}
fn tasks(c: &mut Canvas, x: i32, y: i32, w: i32) {
	for (i, s) in ["Review floor plan", "Order paper", "Finish chapter six"]
		.iter()
		.enumerate()
	{
		let yy = y + 98 * i as i32;
		outline(c, x, yy - 30, 32, 32);
		if i == 1 {
			stroke(c, (x + 4, yy - 18), (x + 14, yy - 7), 4);
			stroke(c, (x + 14, yy - 7), (x + 33, yy - 32), 4)
		}
		label(c, x + 59, yy, s);
	}
	right(c, x + w, y - 111, "1 / 3")
}
fn agenda(c: &mut Canvas, x: i32, y: i32) {
	for (i, (a, b)) in [("09:30", "Studio review"), ("15:00", "Site visit")]
		.iter()
		.enumerate()
	{
		let yy = y + i as i32 * 101;
		label(c, x, yy, a);
		body(c, x + 157, yy, b)
	}
}
fn shelf(c: &mut Canvas, x: i32, y: i32, w: i32, small: bool) {
	for (j, name) in ["Hillside house", "The Last Meridian", "Form & Field"]
		.iter()
		.enumerate()
	{
		let yy = y + (if small { 150 } else { 204 }) * j as i32;
		let ww = if small { 87 } else { 121 };
		art(c, x, yy, ww, ww + 21, j);
		body(c, x + ww + 39, yy + 48, name);
		label(
			c,
			x + ww + 39,
			yy + 105,
			[
				"Notebook    /    12 pages",
				"Book    /    Page 144 of 288",
				"PDF    /    Page 7 of 24",
			][j],
		);
		right(c, x + w, yy + 52, ["09:42", "50%", "29%"][j]);
	}
}
fn home(c: &mut Canvas, t: usize) {
	c.clear();
	top(c, t);
	match t {
		0 => {
			head(c, 90, 462, "Continue working");
			right(c, 836, 456, "Library   >");
			shelf(c, 90, 544, 746, false);
			line(c, 90, 1170, 746);
			head(c, 90, 1271, "Quick notes");
			label(c, 90, 1365, "Morning pages");
			right(c, 836, 1365, "08:30");
			line(c, 90, 1470, 746);
			head(c, 90, 1570, "Favorite apps");
			body(c, 90, 1670, "Calculator      Stopwatch");
			head(c, 955, 462, "This week");
			label(c, 955, 555, "Wednesday, 16 December");
			for i in 0..7 {
				let x = 978 + 85 * i;
				label(
					c,
					x - 12,
					685,
					["M", "T", "W", "T", "F", "S", "S"][i as usize],
				);
				let mut n = Line::new();
				let _ = write!(n, "{}", 14 + i);
				text::draw_centered(&LABEL, c, x, 751, n.as_str(), 0, 255);
				if i == 2 {
					line(c, x - 24, 769, 48)
				}
			}
			agenda(c, 955, 889);
			line(c, 955, 1100, 575);
			head(c, 955, 1201, "Tasks");
			tasks(c, 955, 1312, 575);
			line(c, 955, 1610, 575);
			head(c, 955, 1710, "Pinned");
			body(c, 955, 1814, "Hillside house");
			body(c, 955, 1920, "Light studies");
		}
		1 => {
			eyebrow(c, 90, 455, "On your desk");
			right(c, 1520, 455, "Wednesday, 16 December");
			art(c, 90, 526, 730, 480, 0);
			title(c, 899, 673, "Hillside house");
			body(c, 905, 778, "Studio notebook");
			label(c, 905, 856, "12 pages     /     Today at 09:42");
			head(c, 905, 969, "Resume   >");
			line(c, 90, 1105, 1440);
			eyebrow(c, 90, 1211, "Reading");
			eyebrow(c, 924, 1211, "Today");
			for (i, (s, pct)) in [("The Last Meridian", 50), ("Form & Field", 29)]
				.iter()
				.enumerate()
			{
				let y = 1300 + 276 * i as i32;
				art(c, 90, y, 144, 208, i + 1);
				body(c, 284, y + 65, s);
				label(
					c,
					284,
					y + 132,
					if i == 0 {
						"Book    /    50%"
					} else {
						"PDF    /    29%"
					},
				);
				line(c, 284, y + 182, 471);
				c.fill_rect(284, y + 177, 471 * pct / 100, 10, 255)
			}
			agenda(c, 924, 1358);
			head(c, 924, 1608, "Tasks");
			tasks(c, 924, 1719, 586);
			line(c, 90, 2014, 1440);
			label(c, 90, 2085, "Quick notes      /      Morning pages");
			right(c, 1510, 2085, "Calculator      Stopwatch");
		}
		_ => {
			title(c, 88, 528, "Wednesday");
			right(c, 1524, 514, "December 2026");
			for i in 0..7 {
				let x = 185 + i * 207;
				text::draw_centered(
					&LABEL,
					c,
					x,
					684,
					["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"][i as usize],
					2,
					255,
				);
				let mut n = Line::new();
				let _ = write!(n, "{}", 14 + i);
				text::draw_centered(
					if i == 2 { &BOLD } else { &BODY },
					c,
					x,
					770,
					n.as_str(),
					0,
					255,
				);
				if i == 2 {
					c.fill_rect(x - 33, 800, 66, 8, 255)
				}
			}
			line(c, 90, 885, 1440);
			head(c, 90, 1008, "Schedule");
			agenda(c, 90, 1126);
			head(c, 860, 1008, "Tasks");
			tasks(c, 860, 1119, 650);
			line(c, 90, 1430, 1440);
			head(c, 90, 1540, "Recent documents");
			right(c, 1515, 1535, "View library   >");
			shelf(c, 90, 1616, 1430, true);
		}
	}
}
#[test]
fn compare() {
	let Ok(dir) = std::env::var("ZM_RENDER") else {
		return;
	};
	let mut pixels = vec![0; 1620 * 2160];
	let mut c = Canvas::new(&mut pixels, 1620, 2160);
	for t in 0..4 {
		if t < 3 {
			home(&mut c, t)
		} else {
			c.clear();
			marks::draw(&mut c, 133, 91, 70);
			label(&mut c, 215, 105, "Ballpoint     Medium / Black");
			right(&mut c, 1518, 105, "Tools       Undo       Redo");
			line(&mut c, 90, 170, 1440);
			eyebrow(&mut c, 100, 368, "Studio notebook    /    16 Dec");
			title(&mut c, 95, 527, "Hillside house");
			art(&mut c, 100, 640, 1360, 692, 2);
			body(&mut c, 100, 1510, "North elevation");
			line(&mut c, 100, 1570, 1410);
			for i in 0..4 {
				label(
					&mut c,
					100,
					1680 + i * 94,
					[
						"01     Roof line and skylights",
						"02     Check the garden entrance",
						"03     Materials and finishes",
						"04     December site visit",
					][i as usize],
				)
			}
			let before = c.pixels.to_vec();
			Shell::new().tools(&mut c);
			for (i,(&was,&now)) in before.iter().zip(c.pixels.iter()).enumerate(){
 if !(382..1002).contains(&(i%1620)) || !(1250..1864).contains(&(i/1620)){assert_eq!(was,now,"outside Index palette at {i}");}
}
		}
		let mut out = b"P5\n1620 2160\n255\n".to_vec();
		out.extend(c.pixels.iter().map(|&v| 255 - v));
		std::fs::write(format!("{dir}/study{t}.pgm"), out).unwrap();
	}
}

// Three coordinated navigation studies. Only compiled in the host test.

fn dots(c: &mut Canvas, x: i32, y: i32) {
	for i in 0..3 {
		c.fill_rect(x + i * 18, y, 8, 8, 255)
	}
}

fn sample(c: &mut Canvas, x: i32, y: i32, n: usize, w: i32) {
	let a: &[(i32, i32)] = match n {
		0 => &[
			(4, 78),
			(21, 42),
			(43, 7),
			(47, 5),
			(44, 24),
			(20, 72),
			(40, 49),
			(52, 46),
			(57, 59),
			(72, 49),
			(69, 68),
			(88, 55),
			(110, 18),
			(112, 8),
			(107, 6),
			(90, 44),
			(88, 62),
			(93, 66),
			(129, 43),
			(119, 41),
			(107, 56),
			(108, 65),
			(120, 65),
			(164, 45),
		],
		1 => &[
			(0, 62),
			(32, 35),
			(61, 56),
			(105, 10),
			(164, 59),
			(105, 34),
			(68, 72),
			(29, 60),
			(0, 79),
		],
		_ => &[
			(5, 47),
			(20, 44),
			(70, 55),
			(110, 60),
			(143, 55),
			(155, 42),
			(153, 30),
			(132, 15),
			(96, 9),
			(43, 14),
			(12, 30),
			(2, 51),
			(18, 69),
			(65, 79),
			(129, 72),
			(158, 59),
		],
	};
	for e in a.windows(2) {
		stroke(
			c,
			(x + e[0].0 * w / 168, y + e[0].1 * w / 168),
			(x + e[1].0 * w / 168, y + e[1].1 * w / 168),
			2 + w / 95,
		)
	}
}
fn tabs(c: &mut Canvas, x: i32, y: i32) {
	for (i, s) in TABS.iter().enumerate() {
		let xx = x + [0, 221, 460, 735][i];
		if i == 0 {
			head(c, xx, y, s);
			c.fill_rect(xx, y + 24, 161, 6, 255)
		} else {
			body(c, xx, y, s)
		}
	}
}
fn nav_documents(c: &mut Canvas, x: i32) {
	for (i, (s, m, p)) in [
		("Studio notebook", "Notebook    /    12 pages", ""),
		("The Last Meridian", "Book    /    Page 144 of 288", "50%"),
		("Form & Field", "PDF    /    Page 7 of 24", "29%"),
	]
	.iter()
	.enumerate()
	{
		let y = 542 + 204 * i as i32;
		outline(c, x, y, 120, 150);
		if i == 0 {
			sample(c, x + 11, y + 17, 0, 85);
			sample(c, x + 13, y + 70, 2, 70);
		} else if i == 1 {
			for r in 0..15 {
				c.fill_rect(
					x + 13,
					y + 17 + r * 8,
					if r % 5 == 4 { 55 } else { 94 },
					3,
					255,
				);
			}
		} else {
			outline(c, x + 14, y + 16, 92, 91);
			outline(c, x + 27, y + 30, 39, 59);
			line(c, x + 14, y + 122, 70);
			line(c, x + 14, y + 131, 90);
		}
		body(c, x + 157, y + 48, s);
		label(c, x + 157, y + 105, m);
		right(c, x + 744, y + 52, p);
	}
}
fn nav_study(c: &mut Canvas, t: usize) {
	c.clear();
	marks::draw(c, 125, 94, 75);
	let names = ["Note 02", "Note 01", "Note 03"];
	if t == 0 {
		head(c, 189, 111, "ZMarkable");
		right(
			c,
			1530,
			105,
			"Wi-Fi      Pen 96%      94%      10:26       Settings",
		);
		tabs(c, 90, 265);
		search(c, 1080, 244);
		pen(c, 1190, 212);
		head(c, 1261, 265, "Note");
		list(c, 1425, 226);
		dots(c, 1496, 240);
		line(c, 90, 333, 1440);
		head(c, 90, 469, "Continue working");
		right(c, 846, 463, "Library   >");
		nav_documents(c, 90);
		fly(c, 920, 371, 610, 674, 1448, false);
		head(c, 974, 462, "Drafts");
		right(c, 1474, 456, "+ New note");
		line(c, 974, 503, 502);
		for (i, s) in names.iter().enumerate() {
			let y = 551 + 170 * i as i32;
			outline(c, 974, y, 88, 108);
			sample(c, 985, y + 34, i, 65);
			body(c, 1104, y + 64, s);
			if i == 0 {
				right(c, 1474, y + 61, "Latest")
			} else {
				right(c, 1474, y + 61, ">")
			}
		}
	} else if t == 1 {
		tabs(c, 232, 111);
		right(c, 1530, 106, "94%       10:26        Settings");
		line(c, 90, 171, 1440);
		pen(c, 93, 222);
		head(c, 166, 272, "Note");
		list(c, 383, 235);
		body(c, 453, 271, "Drafts");
		c.fill_rect(383, 300, 198, 5, 255);
		search(c, 1166, 251);
		label(c, 1210, 265, "Find");
		right(c, 1530, 265, "+ New      Edit");
		line(c, 90, 348, 1440);
		for (i, s) in names.iter().enumerate() {
			let x = 90 + 382 * i as i32;
			outline(c, x, 418, 290, 319);
			sample(c, x + 39, 512, i, 211);
			if i == 0 {
				c.fill_rect(x, 418, 290, 8, 255)
			}
			body(c, x, 815, s);
			if i == 0 {
				right(c, x + 290, 811, "Latest")
			}
		}
		let x = 1239;
		outline(c, x, 418, 290, 319);
		c.fill_rect(x + 111, 576, 68, 4, 255);
		c.fill_rect(x + 143, 544, 4, 68, 255);
		body(c, x, 815, "New note");
		line(c, 90, 889, 1440);
		head(c, 90, 1020, "Continue working");
		head(c, 965, 1020, "This week");
	} else {
		head(c, 186, 111, "ZMarkable");
		right(
			c,
			1530,
			105,
			"Wi-Fi      Pen 96%      94%      10:26       Settings",
		);
		line(c, 90, 170, 1440);
		pen(c, 93, 229);
		head(c, 166, 282, "Note");
		list(c, 340, 245);
		c.fill_rect(441, 213, 2, 88, 255);
		tabs(c, 506, 282);
		search(c, 1416, 258);
		dots(c, 1492, 255);
		head(c, 786, 466, "Continue working");
		nav_documents(c, 786);
		fly(c, 90, 375, 590, 700, 360, false);
		eyebrow(c, 144, 465, "Local drafts");
		body(c, 144, 575, "+  New note");
		line(c, 144, 625, 480);
		for (i, s) in names.iter().enumerate() {
			let y = 715 + 135 * i as i32;
			body(c, 144, y, s);
			sample(c, 391, y - 53, i, 109);
			if i == 0 {
				right(c, 626, y - 5, "Last")
			} else {
				right(c, 622, y - 5, ">")
			}
		}
	}
	// Separate sheet, deliberately cropped at writing height.
	let y = 1270;
	if t == 0 {
		arrow(c, 90, y);
		body(c, 163, y + 16, "Back");
		label(c, 397, y + 14, "Note 02");
		pen(c, 735, y - 26);
		body(c, 812, y + 16, "Ballpoint");
		label(c, 1041, y + 13, "M  /  Black");
		body(c, 1284, y + 16, "Undo");
		body(c, 1423, y + 16, "Redo");
		line(c, 90, y + 82, 1440);
	} else if t == 1 {
		arrow(c, 90, y);
		body(c, 163, y + 16, "Back");
		head(c, 704, y + 19, "Note 02");
		right(c, 1530, y + 13, "Undo        Redo");
		line(c, 90, y + 75, 1440);
		pen(c, 90, y + 124);
		body(c, 167, y + 171, "Ballpoint");
		label(c, 451, y + 167, "Medium");
		c.fill_rect(685, y + 142, 70, 7, 255);
		body(c, 813, y + 170, "Black");
		right(c, 1530, y + 167, "Tools   +");
	} else {
		arrow(c, 90, y);
		body(c, 163, y + 16, "Back");
		head(c, 363, y + 19, "Note 02");
		right(c, 1530, y + 13, "Undo         Redo");
		line(c, 90, y + 80, 1440);
		pen(c, 105, y + 149);
		label(c, 91, y + 254, "Tools");
		c.fill_rect(103, y + 323, 55, 7, 255);
		label(c, 118, y + 388, "M");
		c.fill_rect(114, y + 423, 33, 33, 255);
		c.fill_rect(222, y + 137, 2, 311, 255);
	}
	sample(
		c,
		if t == 2 { 380 } else { 192 },
		if t == 1 { y + 233 } else { y + 137 },
		0,
		412,
	);
}
#[test]
fn navigation_gallery() {
	let Ok(dir) = std::env::var("ZM_RENDER") else {
		return;
	};
	let mut pixels = vec![0; 1620 * 2160];
	let mut c = Canvas::new(&mut pixels, 1620, 2160);
	for i in 0..3 {
		nav_study(&mut c, i);
		let mut out = b"P5\n1620 2160\n255\n".to_vec();
		out.extend(c.pixels.iter().map(|&v| 255 - v));
		std::fs::write(format!("{dir}/nav{i}.pgm"), out).unwrap();
	}
}
#[path = "home_concepts.rs"] mod home_concepts;
