// Isolated host audit. Global preference changes must not race the normal suite.
// CARGO_PKG_VERSION=test rustc --edition 2024 --test tests/ui_audit.rs -o build/desk/ui-audit
// build/desk/ui-audit audit_ --test-threads=1
#![allow(dead_code)]
#[path = "../rust/src/ui/mod.rs"]
mod ui;
use ui::{
	HEIGHT, WIDTH,
	canvas::Canvas,
	desk::{Action, Live},
	library::Browser,
	screens::{self, Page},
	settings::{self, Panel},
	workspace::Shell,
};

#[test]
fn audit_sleep_card_alignment() {
	let mut pixels = vec![0; WIDTH * HEIGHT];
	screens::sleep_card(&mut Canvas::new(&mut pixels, WIDTH, HEIGHT));
	for (start, end) in [(0, 895), (895, 1070), (1070, 1240), (1240, HEIGHT)] {
		let mut left = WIDTH;
		let mut right = 0;
		for row in pixels[start * WIDTH..end * WIDTH].chunks_exact(WIDTH) {
			if let Some(x) = row.iter().position(|v| *v != 0) {
				left = left.min(x);
				right = right.max(row.iter().rposition(|v| *v != 0).unwrap());
			}
		}
		assert!(left < right);
		let offset = (left + right + 1) as isize - WIDTH as isize;
		println!(
			"rows {start}..{end} centre offset {} pixels",
			offset as f32 / 2.
		);
		assert!(offset.abs() <= 12);
	}
}

#[test]
fn audit_settings_paths() {
	let mut shell = Shell::new();
	let mut b = Browser::new();
	let mut panel = Panel::Index;
	let mut tap = |x, y| {
		let Action::Select(u, v) = shell.tap(Page::Settings, x, y, &mut b, &mut panel, 0) else {
			panic!("unexpected route at {x},{y}")
		};
		panel.tap(u, v, Live::EMPTY);
		panel
	};
	assert_eq!(tap(920, 1350), Panel::Power);
	for (row, minutes) in [1, 5, 10, 15, 30, 60, 0].into_iter().enumerate() {
		assert_eq!(tap(245, 648), Panel::Choose(settings::SLEEP));
		assert_eq!(tap(240, 650 + 156 * row as i32), Panel::Power);
		assert_eq!(settings::idle_minutes(), minutes);
	}
	assert_eq!(tap(230, 260), Panel::Index);
	assert_eq!(tap(960, 1815), Panel::Reading);
	for (row, key) in [settings::TAPS, settings::SWIPE].into_iter().enumerate() {
		assert_eq!(tap(370, 660 + 173 * row as i32), Panel::Choose(key));
		assert_eq!(tap(240, 805), Panel::Reading);
		assert_eq!(settings::get(key), 1);
		settings::set(key, 0);
	}
	settings::set(settings::SLEEP, 0);
}

#[test]
fn audit_cloud_navigation_and_hitboxes() {
	let mut shell = Shell::new();
	let mut browser = Browser::new();
	let mut panel = Panel::Index;
	let mut tap = |x, y| {
		let Action::Select(u, v) = shell.tap(Page::Settings, x, y, &mut browser, &mut panel, 0)
		else {
			panic!("no route at {x},{y}")
		};
		panel.tap(u, v, Live::EMPTY);
		match panel {
			Panel::Cloud(f) => (f.title(), f.back_title()),
			Panel::Index => ("Settings", ""),
			_ => panic!("wrong page at {x},{y}"),
		}
	};
	assert_eq!(tap(310, 1840), ("Cloud & Sync", "Settings"));
	for (i, title) in [
		"Account & HTTPS server",
		"Sync mode & schedule",
		"Content & exports",
		"Wi-Fi & power",
		"Local storage",
		"Queue & conflicts",
		"History",
		"Files & folders",
	]
	.into_iter()
	.enumerate()
	{
		for x in [110, 1500] {
			assert_eq!(tap(x, 852 + 125 * i as i32), (title, "Cloud & Sync"));
			if i == 1 {
				assert_eq!(tap(x, 977), ("Run automatically", title));
				assert_eq!(tap(620, 248), (title, "Cloud & Sync"));
				assert_eq!(tap(x, 1102), ("Direction", title));
				assert_eq!(tap(115, 248), (title, "Cloud & Sync"));
			}
			assert_eq!(tap(110, 248), ("Cloud & Sync", "Settings"));
		}
	}
	assert_eq!(tap(110, 248), ("Settings", ""));
}

#[test]
fn audit_settings_icons() {
	let mut rendered = Vec::new();
	for i in 0..14 {
		let mut p = vec![0u8; 100 * 100];
		ui::workspace::controls::settings_icon(&mut Canvas::new(&mut p, 100, 100), 20, 20, i);
		assert!(p.iter().filter(|v| **v != 0).count() > 150);
		for (j, v) in p.iter().enumerate() {
			if *v != 0 {
				assert!(
					(20..82).contains(&(j % 100)) && (20..82).contains(&(j / 100)),
					"icon {i}"
				);
			}
		}
		assert!(!rendered.contains(&p));
		rendered.push(p);
	}
}

#[test]
fn audit_annotation_header_and_cards() {
	let mut buffer = vec![0; WIDTH * HEIGHT];
	let mut c = Canvas::new(&mut buffer, WIDTH, HEIGHT);
	for name in ["fold-start", "fold-sleep", "annotation", "confirmation"] {
		match name {
			"fold-start" => screens::logo(&mut c),
			"fold-sleep" => screens::sleep_card(&mut c),
			"annotation" => {
				screens::writing_header(&mut c, 0, true);
				ui::status::draw(
					&mut c,
					Live {
						utc: 1800000000,
						pen: 97,
						..Live::EMPTY
					},
					Some(82),
				);
				for region in [64..315, 640..980, 990..1220, 1240..1580] {
					assert!(
						c.pixels
							.chunks_exact(WIDTH)
							.take(150)
							.any(|r| r[region.clone()].contains(&255))
					);
				}
				let mut side = screens::Side::new();
				side.draw(false);
				side.swap(c.pixels);
			}
			_ => ui::navigation::confirm(&mut c),
		}
		if name.starts_with("fold-") {
			assert_eq!(
				c.pixels[2050 * WIDTH..2140 * WIDTH].contains(&255),
				name == "fold-start"
			);
		}
		if let Ok(dir) = std::env::var("ZM_RENDER") {
			let mut out = b"P5\n1620 2160\n255\n".to_vec();
			out.extend(c.pixels.iter().map(|&v| 255 - v));
			std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
		}
	}
}

#[test]
fn audit_dock_actions() {
	let mut s = Shell::new();
	s.load();
	let mut b = Browser::new();
	let mut panel = Panel::Index;
	for page in [Page::Day, Page::Apps] {
		assert!(s.docked(page, &b));
		for (y, target) in [
			(548, Page::Dashboard),
			(804, Page::Day),
			(932, Page::Apps),
			(1572, Page::Settings),
		] {
			assert!(!s.modal());
			s.tap(page, 104, 84, &mut b, &mut panel, 0);
			assert!(s.modal());
			assert_eq!(
				s.tap(page, 100, y, &mut b, &mut panel, 0),
				Action::Show(target)
			);
			assert!(!s.modal());
		}
		s.tap(page, 104, 84, &mut b, &mut panel, 0);
		assert_eq!(
			s.tap(page, 1310, 450, &mut b, &mut panel, 0),
			Action::Show(page)
		);
		assert!(!s.modal());
	}
	assert_eq!(
		s.tap(Page::Day, 781, 905, &mut b, &mut panel, 0),
		Action::Show(Page::Day)
	);
	assert!(s.modal());
	s.tap(Page::Day, 300, 1700, &mut b, &mut panel, 0);
	assert!(!s.modal());
	for (x, y) in [(500, 530), (500, 1190)] {
		assert_eq!(
			s.tap(Page::Apps, x, y, &mut b, &mut panel, 1000),
			Action::Show(Page::Apps)
		);
	}
	assert!(s.tick(2100));
}

#[test]
fn audit_persistent_strip() {
	let mut frame = vec![0; WIDTH * HEIGHT];
	let mut c = Canvas::new(&mut frame, WIDTH, HEIGHT);
	let mut live = Live {
		utc: 1800000000,
		pen: 100,
		..Live::EMPTY
	};
	for pdf in [false, true] {
		screens::writing_header(&mut c, 0, pdf);
		if !pdf {
			screens::note_action(&mut c, false);
			screens::canvas_scale(&mut c, 256);
		}
		let end = WIDTH * ui::status::HEIGHT;
		assert!(c.pixels[..end].iter().all(|&p| p == 0));
		let controls = c.pixels[end..].to_vec();
		for (wifi, bt) in [(0, 0), (2, 2), (6, 3)] {
			live.radio.wifi = wifi;
			live.radio.bt = bt;
			c.pixels[..end].fill(0);
			ui::status::draw(&mut c, live, Some(100));
			assert_eq!(&c.pixels[end..], &controls);
			for region in [210..425, 940..1110, 1140..1200, 1250..1310, 1470..1540] {
				assert!(
					c.pixels[..end]
						.chunks_exact(WIDTH)
						.any(|r| r[region.clone()].contains(&255))
				);
			}
		}
	}
}

#[test]
fn audit_paper_under_black_pen_and_eraser() {
	use ui::ink::{Ink, NoteView, Point};
	let mut ink = Ink::new();
	let mut pixels = vec![0; WIDTH * HEIGHT];
	ink.paper.prepare(49, NoteView::ORIGIN);
	ink.paper.compose(&mut pixels);
	let point = Point {
		x: 600,
		y: 184 + 72 + 81 * 4,
		pressure: 1400,
		tilt: [0; 2],
		erase: false,
		contact: true,
		in_range: true,
	};
	let i = point.y as usize * WIDTH + point.x as usize;
	let printed = ui::waveform::tag(1);
	assert_eq!(pixels[i], printed);
	assert_eq!(ink.paper.logical(i, 1), 0);
	ink.sample(&mut pixels, point);
	ink.lift();
	assert_eq!(ink.paper.logical(i, 1), 1);
	ink.undo(&mut pixels);
	assert_eq!(ink.paper.logical(i, 1), 0);
	ink.redo(&mut pixels);
	assert_eq!(ink.paper.logical(i, 1), 1);
	ink.sample(
		&mut pixels,
		Point {
			erase: true,
			..point
		},
	);
	ink.lift();
	assert_eq!(ink.paper.logical(i, 1), 0);
	assert_eq!(pixels[i], printed);
}

#[test]
fn audit_packaged_workspace() {
	use ui::touch::Event::*;
	let mut shell = Shell::new();
	let mut browser = Browser::new();
	let page = Page::Dashboard;
	assert_eq!(
		shell.package_event(page, &browser, Up),
		Some(Action::Show(page))
	);
	let mut pixels = vec![0; WIDTH * HEIGHT];
	let info = screens::Info {
		charge_percent: Some(90),
		voltage_mv: 0,
		uptime_s: 100,
		slot: "B",
		version: "test",
	};
	shell.draw(
		&mut Canvas::new(&mut pixels, WIDTH, HEIGHT),
		page,
		&info,
		Live::EMPTY,
		&mut browser,
		0,
		false,
	);
	assert_eq!(pixels[405 * WIDTH + 140], ui::waveform::tag(4));
	if let Ok(dir) = std::env::var("ZM_RENDER") {
		let mut bytes = b"P5\n1620 2160\n255\n".to_vec();
		bytes.extend(pixels.iter().map(|v| 255 - v));
		std::fs::write(format!("{dir}/workspace.pgm"), bytes).unwrap();
	}
	assert_eq!(shell.package_event(page, &browser, Tap(70, 50)), None);
	assert_eq!(
		shell.package_event(page, &browser, Down),
		Some(Action::Show(page))
	);
	assert_eq!(
		shell.package_event(page, &browser, Up),
		Some(Action::Show(page))
	);
	assert_eq!(
		shell.package_event(page, &browser, Tap(200, 800)),
		Some(Action::Show(Page::Home))
	);
}

#[test]
fn audit_native_views_from_package() {
	use ui::{
		layout::View,
		navigation::{self, Choice},
	};
	let mut shell = Shell::new();
	let mut b = Browser::new();
	let mut panel = Panel::Index;
	let mut grey = vec![0; WIDTH * HEIGHT];
	let mut temp = grey.clone();
	let mut c = Canvas::new(&mut grey, WIDTH, HEIGHT);
	let write = |c: &Canvas, name: &str| {
		if let Ok(dir) = std::env::var("ZM_RENDER") {
			let mut out = b"P5\n1620 2160\n255\n".to_vec();
			out.extend(c.pixels.iter().map(|p| 255 - p));
			std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
		}
	};
	shell.index(&mut c, Live::EMPTY);
	let baseline = c.pixels.to_vec();
	panel.layout().draw(&mut c, &mut temp);
	for y in 0..242 {
		let a = (530 + y) * WIDTH + 24;
		let b = (1014 + y) * WIDTH + 830;
		assert_eq!(c.pixels[a..a + 766], baseline[b..b + 766]);
		assert_eq!(c.pixels[b..b + 766], baseline[a..a + 766]);
	}
	write(&c, "pack-settings");
	let (x, y) = panel.layout().point(343, 660).unwrap();
	let Action::Select(a, b) = shell.tap(Page::Settings, x, y, &mut b, &mut panel, 0) else {
		panic!()
	};
	panel.tap(a, b, Live::EMPTY);
	assert_eq!(panel, Panel::Writing);
	c.clear();
	navigation::confirm(&mut c);
	View::Confirm.draw(&mut c, &mut temp);
	for (x, expected) in [
		(410, Choice::Cancel),
		(810, Choice::Discard),
		(1210, Choice::Save),
	] {
		let (a, b) = View::Confirm.point(x, 1145).unwrap();
		assert!(navigation::choice(a, b) == Some(expected));
	}
	write(&c, "pack-confirm");
	screens::writing_header(&mut c, 1, false);
	screens::note_action(&mut c, false);
	screens::canvas_scale(&mut c, 256);
	View::Note.draw(&mut c, &mut temp);
	assert!(c.pixels[WIDTH * 184..].iter().all(|&p| p == 0));
	let mut side = screens::Side::new();
	side.draw(false);
	View::Toolbar.draw(
		&mut Canvas::new(&mut side.0, screens::SIDE_W, screens::SIDE_H),
		&mut temp,
	);
	let prior = c.pixels.to_vec();
	side.swap(c.pixels);
	shell.tools(&mut c);
	View::Tools.draw(&mut c, &mut temp);
	write(&c, "pack-note");
	let (u, v) = View::Tools.point(930, 1780).unwrap();
	assert!(Shell::tool_dismiss(u, v));
	assert!(prior[WIDTH * 184..].iter().all(|&p| p == 0));
}

#[test]
fn audit_packaged_reading_destination() {
	let mut shell = Shell::new();
	let mut b = Browser::new();
	for (x, y, expected) in [(1100, 660, Panel::Reading), (350, 660, Panel::Writing)] {
		let mut panel = Panel::Index;
		let (x, y) = panel.layout().point(x, y).unwrap();
		let Action::Select(a, b) = shell.tap(Page::Settings, x, y, &mut b, &mut panel, 0) else {
			panic!()
		};
		panel.tap(a, b, Live::EMPTY);
		assert_eq!(panel, expected);
	}
	let mut pixels = vec![0; WIDTH * HEIGHT];
	let mut scratch = pixels.clone();
	ui::layout::View::Reader.draw(&mut Canvas::new(&mut pixels, WIDTH, HEIGHT), &mut scratch);
	// Arrow from JSON, on a blank framebuffer without native chrome.
	assert_eq!(pixels[55 * WIDTH + 78], 255);
	assert_eq!(pixels[39 * WIDTH + 94], 255);
}

#[test]
fn audit_note_header_controls() {
	use ui::layout::View;
	for (x, expected) in [
		(55, 0..320),
		(410, 320..635),
		(810, 985..1210),
		(950, 1230..1620),
		(1256, 635..985),
		(1450, 635..985),
	] {
		let (u, v) = View::Note.point(x, 110).unwrap();
		assert!(expected.contains(&u) && (60..170).contains(&v));
	}
	assert!(View::Note.point(310, 110).is_none());
	assert!(View::Local.point(1450, 110).is_none());
	assert_eq!(View::Note.point(810, 200), Some((810, 200)));
	for step in [64, 256, 512] {
		let mut pixels = vec![0; WIDTH * 184];
		let mut temp = pixels.clone();
		let mut c = Canvas::new(&mut pixels, WIDTH, 184);
		screens::writing_header(&mut c, 1, false);
		screens::note_action(&mut c, false);
		screens::canvas_scale(&mut c, step);
		View::Note.draw(&mut c, &mut temp);
		assert!(
			c.pixels
				.chunks_exact(WIDTH)
				.skip(79)
				.take(86)
				.any(|line| line[707..895].iter().any(|v| *v != 0))
		);
	}
}

#[test]
fn audit_paper_dialog_preserves_surroundings() {
	use ui::{layout::View, paper::Picker};
	let (x, y, w, h) = View::gallery();
	let mut p = Picker::new(true, 0);
	let mut pixels = vec![95; WIDTH * HEIGHT];
	let mut c = Canvas::new(&mut pixels, WIDTH, HEIGHT);
	p.draw(&mut c);
	View::Templates.draw(&mut c, &mut vec![0; WIDTH * HEIGHT]);
	for (j, row) in c.pixels.chunks_exact(WIDTH).enumerate() {
		if (y..y + h).contains(&(j as i32)) {
			assert!(
				row[..x as usize]
					.iter()
					.chain(&row[(x + w) as usize..])
					.all(|v| *v == 95)
			);
		} else {
			assert!(row.iter().all(|v| *v == 95));
		}
	}
	assert_eq!(p.tap(x + w - 65, y + 62), None);
	assert!(!p.open);
	let mut p = Picker::new(true, 0);
	assert_eq!(p.tap(x + 40, y + h + 1), None);
	assert!(!p.open);
}

#[test]
fn audit_hot_packages() {
	use ui::{
		content,
		layout::{self, View},
	};
	let mut shell = Shell::new();
	shell.load();
	shell.restore_package();
	assert_eq!(content::active(), 0);
	assert_eq!(content::catalog().packages().count(), 2);
	let mut b = Browser::new();
	let mut panel = Panel::Index;
	let mut tap = |s: &mut Shell, x, y| s.tap(Page::Settings, x, y, &mut b, &mut panel, 0);
	let mut temp = vec![0; WIDTH * HEIGHT];
	let mut grey = temp.clone();
	let mut c = Canvas::new(&mut grey, WIDTH, HEIGHT);
	let mut render = |s: &Shell, name: &str| {
		s.package_preview(&mut c, &mut temp, Live::EMPTY, None);
		if let Ok(dir) = std::env::var("ZM_RENDER") {
			let mut out = b"P5\n1620 2160\n255\n".to_vec();
			out.extend(c.pixels.iter().map(|p| 255 - p));
			std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
		}
		c.pixels.to_vec()
	};
	tap(&mut shell, 1300, 410);
	assert!(shell.choosing_package());
	let first = render(&shell, "pkg-studio");
	tap(&mut shell, 810, 410);
	let other = render(&shell, "pkg-brushes");
	assert_ne!(
		first[620 * WIDTH..728 * WIDTH],
		other[620 * WIDTH..728 * WIDTH]
	);
	assert_ne!(
		first[1070 * WIDTH..1312 * WIDTH],
		other[1070 * WIDTH..1312 * WIDTH]
	);
	assert_eq!(layout::bar(), (382, 1872));
	assert_eq!(content::active(), 0);
	tap(&mut shell, 240, 1945);
	assert!(!shell.modal());
	assert_eq!(content::active(), 0);
	tap(&mut shell, 1300, 410);
	tap(&mut shell, 810, 410);
	tap(&mut shell, 1300, 1945);
	assert_eq!(content::active(), 1);
	assert_eq!(layout::bar(), (382, 1904));
	assert_eq!(View::Settings.point(1100, 620), Some((1100, 620)));
	content::select(&[]);
	assert_eq!(content::active(), 0);
	shell.restore_package();
	assert_eq!(content::active(), 1);
	tap(&mut shell, 1300, 410);
	tap(&mut shell, 370, 410);
	tap(&mut shell, 1300, 1945);
	assert_eq!(content::active(), 0);
	assert_eq!(layout::bar(), (382, 1872));
	assert_ne!(View::Settings.point(1100, 620), Some((1100, 620)));
}
