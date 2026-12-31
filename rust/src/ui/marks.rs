//! ZMarkable. A handwritten Z rendered at the requested native pixel size.
use super::canvas::Canvas;

pub const NAME: &str = "ZMarkable";

// A variable-width pen stroke with a thin exit. Sample the outline once
// at compile time. Points are stored in hundredths of the drawing unit.
const fn signature() -> [(i16, i16); 192] {
	let curves = [
		[(8, 31), (16, 14), (49, 8), (75, 10)],
		[(75, 10), (96, 11), (96, 21), (83, 30)],
		[(83, 30), (64, 44), (42, 60), (27, 74)],
		[(27, 74), (53, 65), (81, 62), (96, 82)],
		[(96, 82), (72, 74), (42, 82), (20, 90)],
		[(20, 90), (5, 95), (0, 84), (12, 71)],
		[(12, 71), (27, 55), (55, 37), (75, 23)],
		[(75, 23), (55, 20), (25, 24), (8, 31)],
	];
	let mut out = [(0, 0); 192];
	let mut i = 0;
	while i < 192 {
		let c = curves[i / 24];
		let t = (i % 24) as i32;
		let s = 24 - t;
		let w = [s * s * s, 3 * s * s * t, 3 * s * t * t, t * t * t];
		let mut j = 0;
		let (mut x, mut y) = (0, 0);
		while j < 4 {
			x += w[j] * c[j].0;
			y += w[j] * c[j].1;
			j += 1;
		}
		out[i] = ((x * 100 / 13824) as i16, (y * 100 / 13824) as i16);
		i += 1;
	}
	out
}
const PEN: [(i16, i16); 192] = signature();

const CROSS: [(i16, i16); 7] = [
	(2300, 5500),
	(3800, 5000),
	(6600, 4600),
	(7700, 4700),
	(6900, 5100),
	(4200, 5600),
	(2800, 5700),
];

/// Scan-convert each closed outline once per row. Both axes sample the
/// centre of a physical dot. Avoid per-pixel point-in-path calculations.
pub fn draw(c: &mut Canvas<'_>, cx: i32, cy: i32, size: i32) {
	for paths in [&PEN[..], &CROSS[..]] {
		for j in 0..size {
			let y = (2 * j + 1) * 5000;
			let mut xs = [0i32; 16];
			let mut n = 0;
			let mut a = paths[paths.len() - 1];
			for &b in paths {
				let ya = i32::from(a.1) * size;
				let yb = i32::from(b.1) * size;
				if (ya > y) != (yb > y) {
					let dx = i32::from(b.0) - i32::from(a.0);
					let x = i32::from(a.0) * size
						+ (i64::from(dx) * i64::from(y - ya) / (i64::from(b.1) - i64::from(a.1)))
							as i32;
					// ceil(x/10000 - 0.5), with all vertices inside the square.
					xs[n] = (x + 4999) / 10000;
					n += 1;
				}
				a = b;
			}
			xs[..n].sort_unstable();
			for pair in xs[..n].as_chunks::<2>().0 {
				c.fill_rect(
					cx - size / 2 + pair[0],
					cy - size / 2 + j,
					pair[1] - pair[0],
					1,
					255,
				);
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn both_sizes_follow_the_pen_outline() {
		for size in [70, 368] {
			let mut pixels = vec![0; size * size];
			draw(
				&mut Canvas::new(&mut pixels, size, size),
				size as i32 / 2,
				size as i32 / 2,
				size as i32,
			);
			let area = pixels.iter().filter(|&&v| v == 255).count();
			assert!(area > size * size / 5 && area < size * size / 2);
			assert!(pixels[..size].iter().all(|&v| v == 0));
			assert_eq!(pixels[size / 2 * size + size / 2], 255);
		}
	}
}
