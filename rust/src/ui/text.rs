//! Text on the canvas, from the glyph tables: every pixel of a glyph
//! lays as much ink as the table says it is covered.

use super::canvas::Canvas;
use super::fonts::{self, Font};

/// A font with the coverage of its glyphs.
pub struct Style {
	pub font: &'static Font,
	pub alpha: &'static [u8],
}

/// The name of the system and the titles.
pub static TITLE: Style = Style {
	font: &fonts::title::FONT,
	alpha: &fonts::title::ALPHA,
};
pub static BOLD: Style = Style {
	font: &fonts::bold::FONT,
	alpha: &fonts::bold::ALPHA,
};
/// The values and the sentences.
pub static BODY: Style = Style {
	font: &fonts::body::FONT,
	alpha: &fonts::body::ALPHA,
};
/// The captions.
pub static LABEL: Style = Style {
	font: &fonts::label::FONT,
	alpha: &fonts::label::ALPHA,
};

impl Style {
	/// How wide `text` is, with `tracking` pixels between the
	/// characters.  Characters the tables do not hold take no room.
	pub fn width(&self, text: &str, tracking: i32) -> i32 {
		let mut width = 0;
		let mut characters = 0;

		for c in text.chars() {
			if let Some(i) = self.font.index_of(c) {
				width += self.font.advance[i] as i32;
				characters += 1;
			}
		}
		width + tracking * (characters - 1).max(0)
	}

	/// Write `text` with its baseline at `y` and its left edge at `x`,
	/// in the ink `ink`, and tell how wide it came out.
	pub fn draw(
		&self,
		canvas: &mut Canvas<'_>,
		x: i32,
		baseline: i32,
		text: &str,
		tracking: i32,
		ink: u8,
	) -> i32 {
		let mut pen = x;
		let mut drawn = 0;

		for c in text.chars() {
			let Some(i) = self.font.index_of(c) else {
				continue;
			};
			if drawn > 0 {
				pen += tracking;
			}
			drawn += 1;

			self.blit(canvas, pen, baseline, i, ink);
			pen += self.font.advance[i] as i32;
		}
		pen - x
	}

	/// Write `text` in capitals: the captions of the screens.
	pub fn draw_uppercase(
		&self,
		canvas: &mut Canvas<'_>,
		x: i32,
		baseline: i32,
		text: &str,
		tracking: i32,
		ink: u8,
	) -> i32 {
		let mut capitals = [0u8; 32];
		let mut length = 0;

		for c in text.bytes() {
			if length == capitals.len() {
				break;
			}
			capitals[length] = c.to_ascii_uppercase();
			length += 1;
		}
		self.draw(
			canvas,
			x,
			baseline,
			core::str::from_utf8(&capitals[..length]).unwrap_or(""),
			tracking,
			ink,
		)
	}

	/// Lay the pixels of the character at the place `index` of the
	/// tables with its pen at `pen` and its baseline at `baseline`.
	fn blit(&self, canvas: &mut Canvas<'_>, pen: i32, baseline: i32, index: usize, ink: u8) {
		let font = self.font;
		let begin = font.offsets[index] as usize;
		let end = font.offsets[index + 1] as usize;
		let alpha = &self.alpha[begin..end];
		let width = font.width[index] as usize;
		let height = font.height[index] as usize;
		let left = pen + font.left[index] as i32;
		let top = baseline + font.top[index] as i32;

		for row in 0..height {
			for col in 0..width {
				let coverage = alpha[row * width + col];
				if coverage > 0 {
					canvas.ink(
						left + col as i32,
						top + row as i32,
						coverage_of(coverage, ink),
					);
				}
			}
		}
	}
}

fn coverage_of(coverage: u8, ink: u8) -> u8 {
	(coverage as u16 * ink as u16 / 255) as u8
}

/// Write `text` centred on `centre_x`.
pub fn draw_centered(
	style: &Style,
	canvas: &mut Canvas<'_>,
	centre_x: i32,
	baseline: i32,
	text: &str,
	tracking: i32,
	ink: u8,
) {
	let width = style.width(text, tracking);
	style.draw(canvas, centre_x - width / 2, baseline, text, tracking, ink);
}

/// Write `text` with its right edge at `right`.
pub fn draw_right(
	style: &Style,
	canvas: &mut Canvas<'_>,
	right: i32,
	baseline: i32,
	text: &str,
	ink: u8,
) {
	let width = style.width(text, 0);
	style.draw(canvas, right - width, baseline, text, 0, ink);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn text_has_width_and_puts_ink() {
		let mut pixels = [0u8; 280 * 90];
		let mut canvas = Canvas::new(&mut pixels, 280, 90);

		let width = BODY.draw(&mut canvas, 10, 60, "Hello", 0, 255);

		assert!(width > 80 && width < 240, "{width}");
		assert!(pixels.iter().any(|&p| p == 255));
		// Nothing above the ascender or below the baseline of a line
		// without descenders.
		assert!(pixels[..280 * 20].iter().all(|&p| p == 0));
		assert!(pixels[280 * 66..].iter().all(|&p| p == 0));
	}

	#[test]
	fn width_counts_the_tracking_once_between_characters() {
		assert_eq!(BODY.width("ab", 0), BODY.width("a", 0) + BODY.width("b", 0));
		assert_eq!(BODY.width("ab", 3), BODY.width("ab", 0) + 3);
		assert_eq!(BODY.width("", 3), 0);
		assert_eq!(LABEL.width("\u{7f}", 0), 0);
	}
}
