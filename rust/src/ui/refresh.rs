//! A frame lives in static storage until the panel releases it. Switching
//! buffers only at run boundaries avoids writing through an active scanout.
use super::{
	encode::{self, HISTORY, WORDS},
	waveform::Profile,
};

use core::sync::atomic::{AtomicU32, Ordering};
static WASHES: AtomicU32 = AtomicU32::new(0);
static HIGHLIGHT_CLEARS: AtomicU32 = AtomicU32::new(0);
static NOTE_CLEARS: AtomicU32 = AtomicU32::new(0);
static DELTAS: AtomicU32 = AtomicU32::new(0);
#[unsafe(no_mangle)]
pub extern "C" fn rust_ui_transfers(full: i32) -> u32 {
	match full {
		3 => &HIGHLIGHT_CLEARS,
		2 => &NOTE_CLEARS,
		1 => &WASHES,
		_ => &DELTAS,
	}
	.load(Ordering::Relaxed)
}

pub trait Panel {
	fn begin(&mut self) -> Result<(), i32>;
	fn send(&mut self, frame: &[u32; WORDS], repeat: usize) -> Result<(), i32>;
	fn end(&mut self) -> Result<(), i32>;
}

#[repr(align(64))]
pub struct Frame(pub [u32; WORDS]);

const WORDS_ACTIVE: usize = encode::ACTIVE * 4;
const BLOCKS: usize = encode::ACTIVE.div_ceil(16);
const _: () = assert!(BLOCKS < u16::MAX as usize);
pub struct Refresh {
	pub profile: Profile,
	pairs: [u16; WORDS_ACTIVE],
	lut: [u8; 4096],
	dirty_blocks: [u16; BLOCKS],
	had_color: bool,
	leaving_note: bool,
	history: [u8; HISTORY],
	pub(crate) frames: [Frame; 2],
	pub valid: bool,
}

// A sweep is a single scan session. Each vertical pixel pair starts its
// complete paper-to-black waveform once. Never re-drive settled pixels.
const GROW: usize = 32;
const STAGGER: usize = 2;
const LAST: usize = 32 * STAGGER + GROW;
fn radius(limit: usize, t: usize) -> usize {
	let t = t.min(GROW);
	1 + (limit - 1) * t * t * (3 * GROW - 2 * t) / (GROW * GROW * GROW)
}
fn fold_scan(frame: &mut [u32; WORDS], profile: &Profile, t: usize) {
	frame.fill(0);
	for i in 0..66usize {
		let delay = (i.max(65 - i) - 33) * STAGGER;
		let Some(age) = t.checked_sub(delay) else {
			continue;
		};
		if age >= GROW + profile.len {
			continue;
		}
		let limit = super::screens::pleat_radius(i as i32, false) as usize / 2;
		let mut inner = 0;
		for birth in 0..=age.min(GROW) {
			let outer = radius(limit, birth);
			let phase = age - birth;
			if phase < profile.len {
				let drive = profile.steps[phase].to_black as u32;
				if drive != 0 {
					// Six columns at x = 27 + 24*i span lanes 3, 0..3, 0.
					let pair = drive * 9;
					for r in inner..outer {
						let mid = super::screens::FOLD_CENTER as usize / 2;
						for y in [mid - 1 - r, mid + r] {
							let k = encode::PAD + y * encode::STRIDE + 6 + i * 6;
							frame[k] = pair << 18;
							frame[k + 1] = drive * encode::PAPER;
							frame[k + 2] = pair;
						}
					}
				}
			}
			inner = outer;
		}
	}
}

impl Refresh {
	pub const fn new() -> Self {
		Self {
			profile: Profile::empty(),
			pairs: [0; WORDS_ACTIVE],
			lut: [0; 4096],
			dirty_blocks: [0; BLOCKS],
			had_color: false,
			leaving_note: false,
			history: [0; HISTORY],
			frames: [const { Frame([0; WORDS]) }; 2],
			valid: false,
		}
	}

	// Only the legacy C logo command uses this borrowed frame. Its caller
	// must keep the display lock until C has stopped scanning it.
	pub fn mask(&mut self, grey: &[u8]) -> &[u32; WORDS] {
		self.valid = false;
		encode::prepare(grey, &mut self.history);
		encode::render(&self.history, None, &mut self.frames[1].0);
		&self.frames[1].0
	}

	// The live pen owns the scanout buffers until its final idle frame has
	// drained. Adopt only that settled image, never a partially sent frame.
	// The high bit is the final binary colour in both canvas encodings.
	pub fn adopt_settled_ink(&mut self, grey: &[u8]) {
		self.prepare_colors(grey, false);
		encode::prepare(grey, &mut self.history);
		self.valid = true;
	}

	// Two vertically adjacent pixels per key, ordered like the LCDIF lanes.
	fn prepare_colors(&mut self, grey: &[u8], white: bool) -> bool {
		use super::{WIDTH, waveform::pigment};
		let mut diff = 0;
		let mut colors = 0;
		for (rows, keys) in grey
			.as_chunks::<{ 2 * WIDTH }>()
			.0
			.iter()
			.zip(self.pairs.as_chunks_mut::<WIDTH>().0)
		{
			for x in 0..WIDTH {
				let to = pigment(rows[x]) as u16 | ((pigment(rows[x + WIDTH]) as u16) << 6);
				let from = if white { 0 } else { keys[x] & 0x1c7 };
				diff |= from ^ to;
				colors |= to;
				keys[x] = (from << 3) | to;
			}
		}
		self.had_color = colors & 0x186 != 0;
		diff != 0
	}
	pub fn leave_note(&mut self) {
		self.leaving_note = true;
	}
	// A saved note is a bitmap. Require two adjacent copies of the
	// Highlighter's 5/16 Bayer pattern below the header. Each pair
	// carries the previous pigment in bits 3..5 and 9..11.
	fn fading_highlight(&self) -> bool {
		use super::{WIDTH, ink::TOP};
		for rows in self.pairs[TOP / 2 * WIDTH..].chunks_exact(2 * WIDTH) {
			let mut prev = false;
			for x in (0..WIDTH).step_by(4) {
				let matches = rows[x] & 0xe38 == 8
					&& rows[x + 1] & 0xe38 == 512
					&& rows[x + 2] & 0xe38 == 8
					&& rows[x + 3] & 0xe38 == 0
					&& rows[WIDTH + x] & 0xe38 == 8
					&& rows[WIDTH + x + 1] & 0xe38 == 0
					&& rows[WIDTH + x + 2] & 0xe38 == 8
					&& rows[WIDTH + x + 3] & 0xe38 == 0
					&& (rows[x] & 7 == 0
						|| rows[WIDTH + x] & 7 == 0
						|| rows[x + 2] & 7 == 0
						|| rows[WIDTH + x + 2] & 7 == 0
						|| (rows[x + 1] >> 6) & 7 == 0);
				if prev && matches {
					return true;
				}
				prev = matches;
			}
		}
		false
	}
	fn chromatic(
		&mut self,
		panel: &mut impl Panel,
		leaving_note: bool,
		highlight: bool,
	) -> Result<(), i32> {
		// Build the list once. Reuse it for every phase and leave idle
		// cache lines at zero in both scanout buffers.
		let mut count = 0;
		for (n, block) in self.pairs.chunks(64).enumerate() {
			if block.iter().any(|&v| ((v ^ (v >> 3)) & 0x1c7) != 0) {
				self.dirty_blocks[count] = n as u16;
				count += 1;
			}
		}
		let clean = leaving_note
			&& self.pairs.iter().any(|&v| {
				let fading = |k: u16| k >= 16 && k & 7 == 0;
				fading(v & 63) || fading(v >> 6)
			});
		let steps = if highlight {
			&self.profile.highlight_exit[..]
		} else if clean {
			&self.profile.note_exit[..]
		} else {
			&self.profile.color[..]
		};
		for (i, run) in steps.chunk_by(|a, b| a == b).enumerate() {
			let row = &run[0];
			for (k, v) in self.lut.iter_mut().enumerate() {
				*v = row[k & 63] | (row[k >> 6] << 3);
			}
			let frame = &mut self.frames[i & 1].0;
			if i < 2 {
				frame.fill(0);
			}
			for &b in &self.dirty_blocks[..count] {
				let first = b as usize * 16;
				let last = (first + 16).min(encode::ACTIVE);
				for (out, key) in frame[encode::PAD + first..encode::PAD + last]
					.iter_mut()
					.zip(self.pairs[first * 4..last * 4].as_chunks::<4>().0)
				{
					let lane = |j: usize| self.lut[key[j] as usize] as u32;
					*out = lane(0) | (lane(1) << 6) | (lane(2) << 12) | (lane(3) << 18);
				}
			}
			panel.send(frame, run.len())?;
		}
		if highlight {
			HIGHLIGHT_CLEARS.fetch_add(1, Ordering::Relaxed);
		}
		if clean || highlight {
			NOTE_CLEARS.fetch_add(1, Ordering::Relaxed);
		}
		Ok(())
	}
	pub fn unfold(&mut self, grey: &mut [u8], panel: &mut impl Panel) -> Result<(), i32> {
		if !self.valid || self.profile.len == 0 {
			return Err(-22);
		}
		self.valid = false;
		panel.begin()?;
		let sent = (0..LAST + self.profile.len).try_for_each(|t| {
			let frame = &mut self.frames[t % 2].0;
			fold_scan(frame, &self.profile, t);
			panel.send(frame, 1)
		});
		let ended = panel.end();
		sent.and(ended)?;
		super::screens::logo(&mut super::canvas::Canvas::new(
			grey,
			super::WIDTH,
			super::HEIGHT,
		));
		self.adopt_settled_ink(grey);
		DELTAS.fetch_add(1, Ordering::Relaxed);
		Ok(())
	}
	pub fn present(&mut self, grey: &[u8], panel: &mut impl Panel) -> Result<(), i32> {
		self.present_page(grey, panel, false)
	}

	pub fn present_page(
		&mut self,
		grey: &[u8],
		panel: &mut impl Panel,
		clean_turn: bool,
	) -> Result<(), i32> {
		if self.profile.len == 0 {
			return Err(-22);
		}
		let leaving_note = core::mem::take(&mut self.leaving_note);
		let full = !self.valid || clean_turn;
		let before = self.had_color;
		let changed = self.prepare_colors(grey, false);
		let highlight = leaving_note && !full && changed && self.fading_highlight();
		let color = highlight || self.had_color || (!full && before);
		encode::prepare(grey, &mut self.history);
		if !changed && self.valid {
			return Ok(());
		}

		self.valid = false;
		if full {
			self.frames[0].0.fill(encode::WASH);
			if color {
				self.prepare_colors(grey, true);
				self.frames[1].0[..encode::PAD].fill(0);
				self.frames[1].0[encode::PAD..].fill(encode::PAPER);
			} else {
				encode::render(&self.history, None, &mut self.frames[1].0);
			}
		} else if !color {
			encode::render(
				&self.history,
				Some(self.profile.steps[0]),
				&mut self.frames[0].0,
			);
		}

		panel.begin()?;
		let sent = if full {
			panel
				.send(&self.frames[0].0, self.profile.wash)
				.and_then(|_| panel.send(&self.frames[1].0, self.profile.settle))
				.and_then(|_| {
					if color {
						self.chromatic(panel, false, false)
					} else {
						Ok(())
					}
				})
		} else if color {
			self.chromatic(panel, leaving_note, highlight)
		} else {
			self.differential(panel)
		};
		// Always drain and power down after a successful begin, even on timeout.
		let ended = panel.end();
		sent.and(ended)?;
		(if full { &WASHES } else { &DELTAS }).fetch_add(1, Ordering::Relaxed);
		self.valid = true;
		Ok(())
	}

	fn differential(&mut self, panel: &mut impl Panel) -> Result<(), i32> {
		let steps = &self.profile.steps[..self.profile.len];
		let mut next = 0;
		for (i, run) in steps.chunk_by(|a, b| a == b).enumerate() {
			let frame = &mut self.frames[next].0;
			if i != 0 {
				encode::render(&self.history, Some(run[0]), frame);
			}
			panel.send(frame, run.len())?;
			next ^= 1;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ui::{
		HEIGHT, WIDTH,
		canvas::Canvas,
		screens::{self, Info, Page},
		waveform::TABLE_SIZE,
	};
	const FILE: &[u8] = include_bytes!("../../../firmware/waveform.eink");

	#[derive(Default)]
	struct Sink {
		starts: usize,
		stops: usize,
		fail: u8,
		previous: usize,
		frames: usize,
		sample: Vec<(u32, u32)>,
	}
	impl Panel for Sink {
		fn begin(&mut self) -> Result<(), i32> {
			self.starts += 1;
			self.previous = 0;
			if self.fail == 1 { Err(1) } else { Ok(()) }
		}
		fn send(&mut self, frame: &[u32; WORDS], repeat: usize) -> Result<(), i32> {
			let ptr = frame.as_ptr() as usize;
			assert_eq!(ptr % 64, 0);
			assert_ne!(ptr, self.previous);
			self.previous = ptr;
			self.frames += repeat;
			self.sample
				.extend(std::iter::repeat_n((frame[0], frame[encode::PAD]), repeat));
			if self.fail == 2 { Err(2) } else { Ok(()) }
		}
		fn end(&mut self) -> Result<(), i32> {
			self.stops += 1;
			if self.fail == 3 { Err(3) } else { Ok(()) }
		}
	}

	fn with_refresh(test: impl FnOnce(&mut Refresh, &mut [u8]) + Send + 'static) {
		// Device storage is static. Give each parallel test its own large stack.
		std::thread::Builder::new()
			.stack_size(32 << 20)
			.spawn(move || {
				let mut r = Refresh::new();
				r.profile.load(FILE, &mut vec![0; TABLE_SIZE]).unwrap();
				test(&mut r, &mut vec![0; WIDTH * HEIGHT]);
			})
			.unwrap()
			.join()
			.unwrap();
	}

	#[test]
	fn restored_highlighter_uses_two_complete_transitions() {
		with_refresh(|r, g| {
			use super::super::{brush::Brush, ink::Point, ink::TOP};
			let p = Point {
				x: 800,
				y: TOP as i32 + 48,
				tilt: [0; 2],
				pressure: 1000,
				contact: true,
				in_range: true,
				erase: false,
			};
			let b = Brush {
				tool: 6,
				size: 1,
				tone: 0,
				eraser: 0,
				layer: 0,
			};
			let stamp = b.stamp(p, 1000, 0);
			for y in TOP..TOP + 96 {
				for x in 760..840 {
					if stamp.covers(x as i32, y as i32, x as i32 - p.x, y as i32 - p.y) {
						g[y * WIDTH + x] = 192;
					}
				}
			}
			let mut sink = Sink::default();
			r.present(g, &mut sink).unwrap();
			r.leave_note();
			g.fill(0);
			let mut s = Sink::default();
			r.present(g, &mut s).unwrap();
			assert_eq!(s.frames, 102);
			assert!(s.sample.iter().all(|&v| v == (0, 0)));
			r.leave_note();
			g[TOP * WIDTH] = 192;
			let mut s = Sink::default();
			r.present(g, &mut s).unwrap();
			assert_eq!(s.frames, 36);
		});
	}
	#[test]
	fn note_exit_cleans_only_fading_pigment_once() {
		with_refresh(|r, g| {
			use super::super::waveform::tag;

			for src in 2..8 {
				g[0] = tag(src);
				g[WIDTH] = tag(1);
				g[1] = tag(4);
				r.adopt_settled_ink(g);
				r.leave_note();
				g[0] = 0;
				g[WIDTH] = 0;
				let mut sink = Sink::default();
				r.present(g, &mut sink).unwrap();
				assert_eq!(sink.frames, 91);
				for (t, &(pad, w)) in sink.sample.iter().enumerate() {
					let mono = if t < 36 {
						r.profile.steps[t].to_white
					} else {
						0
					};
					assert_eq!(
						(pad, w),
						(
							0,
							r.profile.note_exit[t][src as usize * 8] as u32 | ((mono as u32) << 3)
						)
					);
				}
				g[1] = 0;
				let mut regular = Sink::default();
				r.present(g, &mut regular).unwrap();
				assert_eq!(regular.frames, 36);
			}
			g[0] = tag(4);
			r.adopt_settled_ink(g);
			r.leave_note();
			g[WIDTH] = tag(1);
			let mut s = Sink::default();
			r.present(g, &mut s).unwrap();
			assert_eq!(s.frames, 36);
		});
	}
	#[test]
	fn color_pairs_match_all_drives_and_idle_neighbors() {
		with_refresh(|r, g| {
			r.present(g, &mut Sink::default()).unwrap();
			for src in 0..8u8 {
				g[0] = super::super::waveform::tag(src);
				r.adopt_settled_ink(g);
				for dst in 0..8u8 {
					g[0] = super::super::waveform::tag(dst);
					let mut s = Sink::default();
					r.present(g, &mut s).unwrap();
					if src == dst {
						assert_eq!(s.frames, 0);
					} else {
						assert_eq!(s.frames, 36);
						for (t, &pair) in s.sample.iter().enumerate() {
							assert_eq!(
								pair,
								(0, r.profile.color[t][(8 * src + dst) as usize] as u32)
							);
						}
					}
					g[0] = super::super::waveform::tag(src);
					r.adopt_settled_ink(g);
				}
			}
		});
	}
	#[test]
	fn exact_runs_in_both_directions_and_no_power_for_an_identical_bitmap() {
		with_refresh(|r, grey| {
			let mut s = Sink::default();
			for x in [0, 1, WIDTH, WIDTH + 1] {
				grey[x] = 255;
			}
			r.present(grey, &mut s).unwrap();
			assert_eq!(s.frames, 160);
			assert_eq!(s.sample[..80], [(encode::WASH, encode::WASH); 80]);
			assert_eq!(s.sample[80..], [(0, 0x249000); 80]);
			r.present(grey, &mut s).unwrap();
			assert_eq!((s.starts, s.stops, s.frames), (1, 1, 160));
			for reverse in [false, true] {
				for x in [0, 1, WIDTH, WIDTH + 1] {
					grey.swap(x, x + 2);
				}
				let mut s = Sink::default();
				r.present(grey, &mut s).unwrap();
				assert_eq!(s.frames, 36);
				for (i, &sample) in s.sample.iter().enumerate() {
					let b = (b"665555566066665555555555556666666660"[i] - b'0') as u32;
					let w = (b"112222221221112111111121112222123320"[i] - b'0') as u32;
					let (l, h) = if reverse { (b, w) } else { (w, b) };
					assert_eq!(sample, (0, 0x249 * l + 0x249000 * h));
				}
			}
		});
	}

	#[test]
	fn settled_ink_and_menus_leave_background_idle() {
		with_refresh(|r, grey| {
			r.present(grey, &mut Sink::default()).unwrap();
			// Simulate ink delivered directly to the top left and under Tools.
			grey[0] = 192;
			grey[1300 * WIDTH + 520] = 192;
			r.valid = false;
			r.adopt_settled_ink(grey);
			let mut s = Sink::default();
			r.present(grey, &mut s).unwrap();
			assert_eq!(s.starts, 0);
			let sheet = grey.to_vec();
			let mut shell = crate::ui::workspace::Shell::new();
			shell.load();
			shell.tools(&mut Canvas::new(grey, WIDTH, HEIGHT));
			for open in [true, false] {
				if !open {
					grey.copy_from_slice(&sheet);
				}
				let mut sink = Sink::default();
				r.present(grey, &mut sink).unwrap();
				assert_eq!(sink.frames, 36);
				assert!(sink.sample.iter().all(|&pair| pair == (0, 0)));
			}
			r.present_page(grey, &mut s, true).unwrap();
			assert_eq!(s.starts, 0);
			grey[0] = 0;
			r.present_page(grey, &mut s, true).unwrap();
			assert_eq!(s.frames, 160);
		});
	}

	#[test]
	fn begin_send_and_shutdown_errors_force_a_new_wash() {
		with_refresh(|r, grey| {
			r.present(grey, &mut Sink::default()).unwrap();
			for fail in 1..=3 {
				grey[0] ^= 255;
				let mut s = Sink {
					fail,
					..Default::default()
				};
				assert_eq!(r.present(grey, &mut s), Err(fail as i32));
				assert_eq!(s.stops, usize::from(fail != 1));
				assert!(!r.valid);
				let mut retry = Sink::default();
				r.present(grey, &mut retry).unwrap();
				assert_eq!(retry.frames, 160);
				assert!(r.valid);
			}
			r.mask(grey);
			assert!(!r.valid);
		});
	}

	#[test]
	fn fold_wave_starts_at_each_midpoint_and_drains_once() {
		with_refresh(|r, g| {
			screens::boot_mark(&mut Canvas::new(g, WIDTH, HEIGHT));
			r.present(g, &mut Sink::default()).unwrap();
			let mut sink = Sink::default();
			r.unfold(g, &mut sink).unwrap();
			assert_eq!(
				(sink.starts, sink.stops, sink.frames),
				(1, 1, LAST + r.profile.len)
			);
			for i in 0..66usize {
				let limit = screens::pleat_radius(i as i32, false) as usize / 2;
				assert_eq!(radius(limit, 0), 1);
				assert_eq!(radius(limit, GROW), limit);
				for age in 0..GROW {
					assert!(radius(limit, age) <= radius(limit, age + 1));
				}
				let delay = (i.max(65 - i) - 33) * STAGGER;
				let x = 27 + 24 * i;
				for y in 1200..2040 {
					assert_eq!(
						g[y * WIDTH + x] == 255,
						(1650 - 2 * limit..1650 + 2 * limit).contains(&y)
					);
				}
				for phase in 0..r.profile.len {
					let frame = &mut r.frames[0].0;
					fold_scan(frame, &r.profile, delay + phase);
					for y in [824, 825] {
						let k = encode::PAD + y * encode::STRIDE + 6 + i * 6;
						let v = r.profile.steps[phase].to_black as u32;
						assert_eq!(frame[k..k + 3], [v * 9 << 18, v * encode::PAPER, v * 9]);
					}
				}
			}
			assert!(!encode::prepare(g, &mut r.history));
		});
	}
	#[test]
	fn failed_fold_drains_and_invalidates_history() {
		with_refresh(|r, g| {
			r.valid = true;
			let mut sink = Sink {
				fail: 2,
				..Default::default()
			};
			assert!(r.unfold(g, &mut sink).is_err());
			assert_eq!(sink.stops, 1);
			assert!(!r.valid);
		});
	}
	#[test]
	fn prototype_navigation_preserves_targets_across_full_and_fast_transfers() {
		with_refresh(|r, grey| {
			let info = Info {
				charge_percent: None,
				voltage_mv: 0,
				uptime_s: 10,
				slot: "B",
				version: "0.1.0",
			};
			let mut c = Canvas::new(grey, WIDTH, HEIGHT);
			let mut last = vec![0; HISTORY];
			for (i, page) in [Page::Logo, Page::Home, Page::Notes, Page::Grid, Page::Home]
				.into_iter()
				.enumerate()
			{
				screens::draw(&mut c, page, &info);
				let mut sink = Sink::default();
				r.present(c.pixels, &mut sink).unwrap();
				assert_eq!(sink.frames, if i == 0 { 160 } else { 36 });
				for (k, (&key, prev)) in r.history.iter().zip(&mut last).enumerate() {
					let offset = 2 * (k % (WIDTH / 2)) + 2 * WIDTH * (k / (WIDTH / 2));
					assert_eq!(key & 15, *prev);
					*prev = 0;
					for (bit, delta) in [0, WIDTH, 1, WIDTH + 1].into_iter().enumerate() {
						if c.pixels[offset + delta] >= 128 {
							*prev |= 1 << bit;
						}
					}
					assert_eq!(key >> 4, *prev);
				}
			}
		});
	}
}
