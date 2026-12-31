//! Native 1620 x 2160 canvas. Each LCDIF word contains eight independent
//! 3-bit drives. The assumed spatial order follows the stock splash masks.
//! Keep ordering separate from the temporal waveform. Physical orientation
//! and scan timing still need independent validation on the device.
use super::{HEIGHT, WIDTH, waveform::Step};

pub const STRIDE: usize = WIDTH / 4;
pub const PAD: usize = STRIDE * 4;
pub const ACTIVE: usize = STRIDE * (HEIGHT / 2);
pub const WORDS: usize = ACTIVE + PAD;
pub const HISTORY: usize = 2 * ACTIVE;
pub const PAPER: u32 = 0x249249;
pub const WASH: u32 = PAPER * 6;

// One byte per 2x2 tile, with old and new ink in separate nibbles.
// A pixel never borrows coverage from its neighbours.
pub fn prepare(grey: &[u8], history: &mut [u8]) -> bool {
	assert_eq!(grey.len(), WIDTH * HEIGHT);
	assert_eq!(history.len(), HISTORY);
	let mut changes = 0;
	for (rows, keys) in grey
		.as_chunks::<{ 2 * WIDTH }>()
		.0
		.iter()
		.zip(history.as_chunks_mut::<{ WIDTH / 2 }>().0)
	{
		let (top, bottom) = rows.split_at(WIDTH);
		for ((a, b), key) in top
			.as_chunks::<2>()
			.0
			.iter()
			.zip(bottom.as_chunks::<2>().0)
			.zip(keys)
		{
			let from = *key >> 4;
			let to = (a[0] >> 7) | (b[0] >> 7) << 1 | (a[1] >> 7) << 2 | (b[1] >> 7) << 3;
			changes |= from ^ to;
			*key = from | (to << 4);
		}
	}
	changes != 0
}

fn half(key: u8, drive: Option<Step>) -> u32 {
	let dots = |v: u8| {
		let v = u32::from(v);
		(v & 1) | ((v & 2) << 2) | ((v & 4) << 4) | ((v & 8) << 6)
	};
	let new = dots(key >> 4);
	match drive {
		None => 0x249 ^ new,
		Some(step) => {
			let old = dots(key);
			((new & !old) * u32::from(step.to_black)) | ((old & !new) * u32::from(step.to_white))
		}
	}
}

pub fn render(history: &[u8], drive: Option<Step>, frame: &mut [u32]) {
	assert_eq!(frame.len(), WORDS);
	assert_eq!(history.len(), HISTORY);
	let mut lookup = [0u32; 256];
	for (i, w) in lookup.iter_mut().enumerate() {
		*w = half(i as u8, drive);
	}
	frame[..PAD].fill(0);
	for (out, &[left, right]) in frame[PAD..].iter_mut().zip(history.as_chunks::<2>().0) {
		*out = lookup[left as usize] | (lookup[right as usize] << 12);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn stock_paper_is_eight_packed_ones() {
		assert_eq!(PAPER, (0..8).map(|p| 1u32 << (3 * p)).sum::<u32>());
		assert_eq!(WASH, 0xdb6db6);
		assert_eq!((STRIDE, WORDS), (405, 439020));
		assert_eq!(half(0, None), 0x249);
		assert_eq!(half(0xf0, None), 0);
	}

	#[test]
	fn every_subpixel_receives_its_own_drive_or_idle() {
		let step = Step {
			to_black: 6,
			to_white: 2,
		};
		for key in 0..=255u8 {
			let w = half(key, Some(step));
			for lane in 0..4 {
				let ink = |k: u8| k & (1 << lane) != 0;
				let expected = match (ink(key), ink(key >> 4)) {
					(false, true) => 6,
					(true, false) => 2,
					_ => 0,
				};
				assert_eq!((w >> (3 * lane)) & 7, expected, "key {key} lane {lane}");
			}
			assert_eq!(w >> 12, 0);
		}
	}
	#[test]
	fn each_native_dot_can_change_independently() {
		let mut grey = vec![0; WIDTH * HEIGHT];
		let mut history = vec![0; HISTORY];
		let mut frame = vec![0; WORDS];
		// All 256 masks, one per word, including isolated single pixels.
		for mask in 0..=255 {
			for lane in 0..8 {
				grey[WIDTH * (lane % 2) + 4 * mask + lane / 2] =
					if mask & (1 << lane) == 0 { 127 } else { 128 };
			}
		}
		grey[WIDTH * HEIGHT - 1] = 255;
		assert!(prepare(&grey, &mut history));
		render(&history, None, &mut frame);
		assert!(frame[..PAD].iter().all(|&x| x == 0));
		for mask in 0..=255 {
			for lane in 0..8 {
				assert_eq!(
					(frame[PAD + mask] >> (lane * 3)) & 7,
					u32::from(mask & (1 << lane) == 0)
				);
			}
		}
		assert_eq!(frame[WORDS - 1], PAPER ^ (1 << 21));
		assert!(!prepare(&grey, &mut history));
		render(
			&history,
			Some(Step {
				to_black: 5,
				to_white: 1,
			}),
			&mut frame,
		);
		assert!(frame.iter().all(|&x| x == 0));
	}
}
