// Feed synthetic Elan reports through the production input and ink path.
// Only the tool selection is injected, keeping concurrent tests isolated.
use crate::ui::{canvas::Canvas, desk, settings};
#[test]
fn brush_sheet() {
	let mut g = vec![0; WIDTH * HEIGHT];
	let mut ink = Ink::new();
	let mut seq = 0;
	let mut clock = 0u32;
	let mut sheet = vec![0; WIDTH * HEIGHT];
	let mut c = Canvas::new(&mut sheet, WIDTH, HEIGHT);
	desk::body(&mut c, 70, 94, "ZMarkable");
	desk::label(&mut c, 440, 92, "PRESSURE");
	desk::label(&mut c, 865, 92, "SPEED");
	desk::label(&mut c, 1250, 92, "TURN");
	for (tool, name) in settings::TOOLS.iter().enumerate() {
		let y = 245 + tool as i32 * 202;
		c.fill_rect(70, y - 100, 1480, 2, 255);
		desk::label(&mut c, 70, y + 10, name);
		ink.test_tool = Some(tool);
		for part in 0..3 {
			let mut send = |x: i32, y: i32, force: u16, dt: u32| {
				let mut b = packet(
					(15340 - (y * 15340 + 1079) / 2159) as u16,
					((x * 11180 + 809) / 1619) as u16,
					3,
				);
				b[6..8].copy_from_slice(&force.to_le_bytes());
				b[9..11].copy_from_slice(&(-320i16).to_le_bytes());
				b[13] = 100;
				b[41] = b[..41].iter().copied().fold(0u8, u8::wrapping_add);
				clock += dt * MS;
				let next = seq + 1;
				assert!(ink.report(&mut g, &mut seq, next, &b, clock).is_some());
			};
			for i in 0i32..=80 {
				let x = 405 + part * 395 + 4 * i;
				match part {
					0 => send(x, y, (3900 - 92 * (i - 40).abs()) as u16, 5),
					1 => send(x, y, 2000, if i < 40 { 10 } else { 1 }),
					_ => send(x, y + ((i % 40) - 20).abs() * 5 - 50, 1750, 5),
				}
			}
			ink.lift();
		}
		assert_eq!(ink.overflow, 0);
		assert!(ink.pending() > 0);
		for (dst, src) in c.pixels.iter_mut().zip(g.iter()) {
			if src & WANT != 0 {
				*dst = 255;
			}
		}
		ink.reset(&mut g);
		g.fill(0);
	}
	if let Ok(path) = std::env::var("INK_SHEET") {
		std::fs::write(
			path,
			c.pixels
				.iter()
				.take(WIDTH * 1980)
				.map(|p| 255 - p)
				.collect::<Vec<_>>(),
		)
		.unwrap();
	}
}
