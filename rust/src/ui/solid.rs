//! Native-size monochrome controls. The renderer never rescales a mask,
//! modifies paper behind the cutouts or writes palette tags.
use super::canvas::Canvas;

#[derive(Clone, Copy)]
pub struct Icon(usize, usize);
include!("solid_data.rs");

impl Icon {
	pub fn draw(self, c: &mut Canvas, cx: i32, cy: i32) {
		let Self(start, size) = self;
		let pitch = size.div_ceil(8);
		let left = cx - (size / 2) as i32;
		let top = cy - (size / 2) as i32;
		let mask = &MASKS[start..start + pitch * size];
		for (y, row) in mask.chunks_exact(pitch).enumerate() {
			for (i, &byte) in row.iter().enumerate() {
				let mut bits = byte;
				while bits != 0 {
					let x = (8 * i + 7) as i32 - bits.trailing_zeros() as i32;
					c.ink(left + x, top + y as i32, 255);
					bits &= bits - 1;
				}
			}
		}
	}
}

// Keep the gauge proportional, including an empty battery at zero.
pub fn battery(c: &mut Canvas, x: i32, y: i32, level: Option<u8>) {
	for dy in 0..28 {
		let inset = match dy.min(27 - dy) {
			0 => 4,
			1 => 2,
			2 | 3 => 1,
			_ => 0,
		};
		if !(5..23).contains(&dy) {
			c.fill_rect(x + inset, y + dy, 52 - 2 * inset, 1, 255);
		} else {
			c.fill_rect(x, y + dy, 5, 1, 255);
			c.fill_rect(x + 47, y + dy, 5, 1, 255);
		}
	}
	c.fill_rect(x + 54, y + 8, 5, 12, 255);
	if let Some(n) = level {
		let width = (36 * n.min(100) as i32 + 99) / 100;
		c.fill_rect(x + 8, y + 8, width, 12, 255);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn atlas_bounds_and_coverage() {
		let mut buf = vec![0; 1080 * 960];
		let mut c = Canvas::new(&mut buf, 1080, 960);
		let mut offset = 0;
		for (n, &icon) in ALL.iter().enumerate() {
			let Icon(start, size) = icon;
			assert_eq!(start, offset);
			let pitch = size.div_ceil(8);
			offset += pitch * size;
			let mask = &MASKS[start..offset];
			let ink = mask.iter().map(|b| b.count_ones() as usize).sum::<usize>();
			assert!(
				ink > size * size / 16 && ink < size * size * 9 / 10,
				"icon {n}"
			);
			for row in mask.chunks_exact(pitch) {
				assert_eq!(row[pitch - 1] & ((1 << (pitch * 8 - size)) - 1), 0);
			}
			icon.draw(&mut c, (n % 9 * 120 + 60) as i32, (n / 9 * 120 + 60) as i32);
		}
		assert_eq!(offset, MASKS.len());
		assert_eq!(&MASKS[..2880], include_bytes!("quick-solid.bin"));
		if let Ok(dir) = std::env::var("QUICK_PREVIEW") {
			std::fs::write(std::format!("{dir}/solid.gray"), buf).unwrap();
		}
	}
}
