//! A grey canvas: a byte a pixel, 0 paper and 255 ink.  Whatever is
//! drawn composites the way layers of ink do, so that a shape drawn over
//! another is not lighter where they overlap.

/// The canvas in `pixels`, row by row from the top.
pub struct Canvas<'a> {
	pub width: usize,
	pub height: usize,
	pub pixels: &'a mut [u8],
}

impl<'a> Canvas<'a> {
	pub fn new(pixels: &'a mut [u8], width: usize, height: usize) -> Self {
		assert!(pixels.len() >= width * height);
		Self {
			width,
			height,
			pixels: &mut pixels[..width * height],
		}
	}

	/// Paper everywhere.
	pub fn clear(&mut self) {
		self.pixels.fill(0);
	}

	/// The ink of a pixel, 0 outside the canvas.
	#[cfg(test)]
	pub fn ink_at(&self, x: i32, y: i32) -> u8 {
		match (usize::try_from(x), usize::try_from(y)) {
			(Ok(x), Ok(y)) if x < self.width && y < self.height => self.pixels[y * self.width + x],
			_ => 0,
		}
	}

	/// Lay ink of the coverage `ink` on a pixel, 255 for solid.  What
	/// was there shows through where the new ink is thin.
	pub fn ink(&mut self, x: i32, y: i32, ink: u8) {
		let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
			return;
		};
		if x >= self.width || y >= self.height {
			return;
		}
		let below = self.pixels[y * self.width + x] as u16;
		let v = (below + (255 - below) * ink as u16 / 255) as u8;
		self.pixels[y * self.width + x] = match v {
			241..=246 => {
				if ink == 0 {
					below as u8
				} else {
					247
				}
			}
			_ => v,
		};
	}
	// Preview samples already contain panel tags. Preserve the paper
	// background and avoid treating those tags as alpha coverage.
	pub fn preview(&mut self, x: i32, y: i32, w: usize, h: usize, pixels: &[u8]) {
		if x < 0 || y < 0 || x as usize + w > self.width || y as usize + h > self.height {
			return;
		}
		for (row, src) in pixels.chunks_exact(w).take(h).enumerate() {
			let a = (y as usize + row) * self.width + x as usize;
			for (dst, &v) in self.pixels[a..a + w].iter_mut().zip(src) {
				if v != 0 {
					*dst = v;
				}
			}
		}
	}
	pub fn swatch(&mut self, x: i32, y: i32, w: i32, h: i32, id: u8) {
		for yy in y.max(0)..(y + h).min(self.height as i32) {
			let row = yy as usize * self.width;
			if let Some(slice) = self.pixels[row..row + self.width]
				.get_mut(x.max(0) as usize..(x + w).max(0).min(self.width as i32) as usize)
			{
				slice.fill(super::waveform::tag(id));
			}
		}
	}

	/// Fill a rectangle with ink, its corner at `x` and `y`.
	pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, ink: u8) {
		for row in y..y + height {
			for col in x..x + width {
				self.ink(col, row, ink);
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn preview_keeps_paper_and_exact_color_tags() {
		let mut p = [0u8; 10];
		p[1] = 255;
		Canvas::new(&mut p, 5, 2).preview(1, 0, 4, 2, &[0, 241, 242, 243, 244, 245, 246, 255]);
		assert_eq!(p, [0, 255, 241, 242, 243, 0, 244, 245, 246, 255]);
	}
	#[test]
	fn layers_of_ink_add_up() {
		let mut pixels = [0u8; 4];
		let mut canvas = Canvas::new(&mut pixels, 2, 2);

		canvas.ink(1, 0, 128);
		assert_eq!(canvas.ink_at(1, 0), 128);
		canvas.ink(1, 0, 128);
		assert_eq!(canvas.ink_at(1, 0), 191);
		canvas.ink(1, 0, 255);
		assert_eq!(canvas.ink_at(1, 0), 255);
	}

	#[test]
	fn what_is_outside_is_left_alone() {
		let mut pixels = [7u8; 4];
		let mut canvas = Canvas::new(&mut pixels, 2, 2);

		canvas.ink(-1, 0, 255);
		canvas.ink(2, 0, 255);
		canvas.ink(0, 2, 255);
		assert_eq!(canvas.pixels, [7; 4]);
		assert_eq!(canvas.ink_at(-1, 0), 0);
	}
}
