//! Incremental ink on the native panel. Each pixel runs the validated
//! differential waveform independently. No heap and no frame-sized scan
//! between pen reports.
#[cfg(not(test))]
unsafe extern "C" {
	fn cloud_point(x: i32, y: i32, width: i32, pressure: i32, tool: i32, start: i32, tone: i32);
	fn cloud_history(mode: i32);
}
use super::{
	HEIGHT, WIDTH,
	encode::{PAD, STRIDE, WORDS},
	waveform::Profile,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
	pub x: i32,
	pub y: i32,
	pub pressure: u16,
	pub tilt: [i16; 2],
	pub erase: bool,
	pub contact: bool,
	pub in_range: bool,
}

pub fn decode(data: &[u8]) -> Option<Point> {
	if data.len() != 42
		|| data[0] != 7
		|| data[..41].iter().copied().fold(0u8, u8::wrapping_add) != data[41]
	{
		return None;
	}
	let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
	let (a, b) = (word(2) as i32, word(4) as i32);
	let flags = data[1];
	let contact = flags & 1 != 0 && flags & 18 != 0;
	if contact && (a > 15340 || b > 11180) {
		return None;
	}
	Some(Point {
		x: (b * (WIDTH as i32 - 1) + 5590) / 11180,
		y: ((15340 - a) * (HEIGHT as i32 - 1) + 7670) / 15340,
		pressure: word(6).min(4096),
		tilt: [word(11) as i16, word(9) as i16],
		erase: flags & 24 != 0,
		in_range: flags & 1 != 0,
		contact,
	})
}

/// A short blank scan bridges gaps between strokes. Only a new approach
/// or real pixel changes extend the deadline, never stationary hover.
#[derive(Default)]
pub struct Approach {
	near: bool,
	until: i64,
}

impl Approach {
	pub fn observe(&mut self, p: Point, changed: bool, now: i64) {
		if !p.in_range {
			self.until = 0;
		} else if changed || !self.near {
			self.until = now + 900;
		}
		self.near = p.in_range;
	}

	pub fn remaining(&self, now: i64) -> i32 {
		(self.until - now).clamp(0, 900) as i32
	}
}

// Per-pixel storage reuses Display.grey during the exclusive pen session.
// Bits 7 and 6 are the destination in flight and the latest request.
// Low six bits count steps starting at one, zero means idle.
const TARGET: u8 = 128;
const WANT: u8 = 64;
const PHASE: u8 = 63;
pub const TOP: usize = 184;
const LIMIT: usize = 131072;
const DEPTH: usize = 20;
const PER_STROKE: usize = 65536;
// A slot is one complete stroke. Rotating the cursor never copies earlier
// strokes. Bits 6..27 are a pixel index, 3..5 the new and 0..2 the old ink.
#[cfg(not(test))]
pub type StrokeBuffer = [u32; DEPTH * PER_STROKE];
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteView {
	pub x: i64,
	pub y: i64,
	pub step: u32,
	pub reserved: u32,
}
impl NoteView {
	pub const ORIGIN: Self = Self {
		x: 0,
		y: 0,
		step: 256,
		reserved: 0,
	};
}
struct History {
	views: [NoteView; DEPTH],
	#[cfg(not(test))]
	data: &'static mut StrokeBuffer,
	#[cfg(test)]
	data: Vec<u32>,
	lengths: [usize; DEPTH],
	cursor: usize,
	past: usize,
	future: usize,
}
impl History {
	const fn new(#[cfg(not(test))] data: &'static mut StrokeBuffer) -> Self {
		Self {
			#[cfg(not(test))]
			data,
			#[cfg(test)]
			data: Vec::new(),
			views: [NoteView::ORIGIN; DEPTH],
			lengths: [0; DEPTH],
			cursor: 0,
			past: 0,
			future: 0,
		}
	}
	fn clear(&mut self) {
		self.past = 0;
		self.future = 0;
	}
	fn start(&mut self) {
		self.future = 0;
		self.past = (self.past + 1).min(DEPTH);
		self.cursor = (self.cursor + 1) % DEPTH;
		self.lengths[self.cursor] = 0;
	}
	fn record(&mut self, value: u32) {
		let len = &mut self.lengths[self.cursor];
		if *len >= PER_STROKE {
			// Never undo a fragment, nor replay older edits over a newer
			// untracked stroke.
			self.clear();
			return;
		}
		let at = self.cursor * PER_STROKE + *len;
		#[cfg(test)]
		if self.data.len() <= at {
			self.data.resize(at + PER_STROKE, 0);
		}
		self.data[at] = value;
		*len += 1;
	}
}

const MS: u32 = 8000; // 8 MHz Elan IRQ timer, asserted at build time.

// Keep raw pressure intact for diagnostics. A moving tip can keep
// reporting exactly the same high force and tilt for over a second.
// Bound only that case. Real decreases take effect on the same report.
struct Brush {
	anchor: Option<(Point, u32)>,
	limited: bool,
	events: u32,
	max_ms: u32,
	held: u16,
}

impl Brush {
	const fn new() -> Self {
		Self {
			anchor: None,
			limited: false,
			events: 0,
			max_ms: 0,
			held: 0,
		}
	}

	fn width_input(&mut self, p: Point, at: u32) -> u16 {
		if !p.contact || p.erase || p.pressure <= 2304 {
			self.anchor = None;
			self.limited = false;
			return p.pressure;
		}
		let Some((a, start)) = self
			.anchor
			.filter(|(a, _)| a.pressure == p.pressure && a.tilt == p.tilt)
		else {
			self.anchor = Some((p, at));
			self.limited = false;
			return p.pressure;
		};
		let age = at.wrapping_sub(start) / MS;
		if !self.limited && (age < 96 || (p.x - a.x).abs().max((p.y - a.y).abs()) < 12) {
			return p.pressure;
		}
		if !self.limited {
			self.limited = true;
			self.events += 1;
		}
		if age > self.max_ms {
			self.max_ms = age;
			self.held = p.pressure;
		}
		let fade = age.saturating_sub(96).min(96);
		p.pressure - ((p.pressure as u32 - 2048) * fade / 96) as u16
	}
}

pub struct Ink {
	pub pdf: bool,
	pub side: bool,
	pub erasing: bool,
	pub view: NoteView,
	pub paper: super::paper::Paper,
	pub base: [u8; 1440 * 1800 / 8],
	layer: u32,
	speed: i32,
	at: u32,
	anchor: Option<Point>,
	still: Option<(i32, i32, u32)>,
	snapped: bool,
	#[cfg(test)]
	force_snap: bool,
	#[cfg(test)]
	test_tool: Option<usize>,
	#[cfg(test)]
	test_tone: Option<usize>,
	history: History,
	active: [u32; LIMIT],
	color_pair: [u8; LIMIT],
	dirty: [u64; WORDS.div_ceil(1024)],
	count: usize,
	last: Option<Point>,
	weak: bool,
	brush: Brush,
	pub early_lifts: u32,
	pub rejected: u32,
	pub overflow: u32,
}

impl Ink {
	pub const fn new(
		#[cfg(not(test))] data: &'static mut StrokeBuffer,
		#[cfg(not(test))] masks: &'static mut [[u8; WIDTH * HEIGHT / 8]; 2],
	) -> Self {
		Self {
			pdf: false,
			side: false,
			erasing: false,
			view: NoteView::ORIGIN,
			paper: super::paper::Paper::new(
				#[cfg(not(test))]
				masks,
			),
			base: [0; 1440 * 1800 / 8],
			layer: 0,
			speed: 0,
			at: 0,
			anchor: None,
			still: None,
			snapped: false,
			#[cfg(test)]
			force_snap: false,
			#[cfg(test)]
			test_tool: None,
			#[cfg(test)]
			test_tone: None,
			history: History::new(
				#[cfg(not(test))]
				data,
			),
			dirty: [0; WORDS.div_ceil(1024)],
			active: [0; LIMIT],
			color_pair: [0; LIMIT],
			count: 0,
			last: None,
			weak: false,
			brush: Brush::new(),
			early_lifts: 0,
			rejected: 0,
			overflow: 0,
		}
	}

	pub fn reset(&mut self, grey: &mut [u8]) {
		self.count = 0;
		self.lift();
		self.history.clear();
		self.weak = false;
		self.brush = Brush::new();
		self.early_lifts = 0;
		self.rejected = 0;
		self.overflow = 0;
		Self::restore_pixels(grey);
	}

	// The panel uses full intensity (255). In the live ink buffer the low
	// six bits encode an active transition, so settled black cannot be 255.
	pub fn restore_pixels(grey: &mut [u8]) {
		for g in grey {
			*g = super::waveform::tag(super::waveform::pigment(*g));
		}
	}

	pub fn pending(&self) -> usize {
		self.count
	}

	pub fn drawing(&self) -> bool {
		self.last.is_some()
	}
	pub fn busy(&self) -> bool {
		self.count != 0
	}

	pub fn pixel(&mut self, grey: &mut [u8], i: usize, black: bool) {
		self.paint(grey, i, black as u8);
	}
	fn wanted(v: u8) -> u8 {
		match v {
			48..=63 => v & 7,
			241..=246 => v - 239,
			_ => u8::from(v & WANT != 0),
		}
	}
	fn mark(&mut self, grey: &mut [u8], i: usize, dest: u8) {
		let visible = self.paper.apply(i, dest);
		self.paint(grey, i, visible);
	}
	fn paint(&mut self, grey: &mut [u8], i: usize, dest: u8) {
		let v = grey[i];
		let src = Self::wanted(v);
		if src == dest {
			return;
		}
		if (48..=63).contains(&v) {
			grey[i] = (v & !7) | dest;
			return;
		}
		if src >= 2 || dest >= 2 {
			if v & PHASE != 0 && src < 2 {
				// A rapid undo can request colour before a mono pulse train
				// has finished. The queue retains its phase and target so
				// recording the request needs no search through active pixels.
				grey[i] = 48 + dest;
				return;
			}
			if self.count == LIMIT {
				self.overflow = self.overflow.saturating_add(1);
				return;
			}
			self.active[self.count] = i as u32;
			self.color_pair[self.count] = src * 8 + dest;
			grey[i] = 56 + dest;
			self.count += 1;
			return;
		}
		let black = dest != 0;
		if (v & WANT != 0) == black {
			return;
		}
		if v & PHASE != 0 {
			grey[i] = v ^ WANT;
			return;
		}
		if self.count == LIMIT {
			self.overflow = self.overflow.saturating_add(1);
			return;
		}
		grey[i] = if black { TARGET | WANT | 1 } else { 1 };
		self.active[self.count] = i as u32 | ((grey[i] as u32) << 22);
		self.count += 1;
	}

	pub fn report(
		&mut self,
		grey: &mut [u8],
		previous: &mut u32,
		seq: u32,
		bytes: &[u8],
		cycles: u32,
	) -> Option<(Point, bool)> {
		if seq != previous.wrapping_add(1) {
			self.lift();
		}
		*previous = seq;
		let Some(mut p) = decode(bytes) else {
			self.lift();
			return None;
		};
		// Elan contact can persist while TX1 has already fallen into
		// the hover range. Break the line before rasterization. Keep
		// the pressure curve and the independent eraser path intact.
		p.erase |= self.erasing;
		let tx1 = bytes[13];
		let threshold = if self.weak { 76 } else { 70 };
		if !p.contact || p.erase || tx1 == 0 {
			self.weak = false;
		} else if tx1 < threshold {
			if !self.weak && self.last.is_some_and(|s| !s.erase) {
				self.early_lifts += 1;
			}
			self.weak = true;
			self.rejected += 1;
			p.contact = false;
		} else {
			self.weak = false;
		}
		let before = self.pending();
		let pressure = self.brush.width_input(p, cycles);
		let point = Point { pressure, ..p };
		if let Some(q) = self.last {
			let dt = cycles.wrapping_sub(self.at).max(MS);
			let dx = p.x - q.x;
			let dy = p.y - q.y;
			let distance = ((dx * dx + dy * dy) as u32).isqrt();
			let speed = (distance as u64 * MS as u64 * 5 / dt as u64).min(40) as i32;
			// Low-pass only the speed signal. Never queue positions or delay lift.
			self.speed = (self.speed * 2 + speed + 1) / 3;
		}
		self.at = cycles;
		if self.snap_enabled() && p.contact && !p.erase && self.last.is_some() {
			match self.still {
				Some((x, y, t)) if (p.x - x).abs() <= 5 && (p.y - y).abs() <= 5 => {
					if !self.snapped
						&& self.history.past > 0
						&& self.history.lengths[self.history.cursor] < 40000
						&& self.history.lengths[self.history.cursor] + self.count <= LIMIT
						&& cycles.wrapping_sub(t) > MS * 480
						&& let Some(a) = self.anchor
						&& (a.x - p.x).abs().max((a.y - p.y).abs()) >= 100
					{
						self.replay(grey, false);
						#[cfg(not(test))]
						unsafe {
							if !self.pdf {
								cloud_history(2);
							}
						}
						self.history.start();
						self.history.views[self.history.cursor] = self.view;
						self.last = Some(a);
						self.snapped = true;
					}
				}
				_ => self.still = Some((p.x, p.y, cycles)),
			}
		}
		self.sample(grey, point);
		Some((p, self.pending() != before))
	}

	fn snap_enabled(&self) -> bool {
		#[cfg(test)]
		if self.force_snap {
			return true;
		}
		super::settings::get(super::settings::SNAP) == 1
	}
	pub fn held_force(&self) -> (u32, u32, u16) {
		(self.brush.events, self.brush.max_ms, self.brush.held)
	}

	pub fn history_view(&self, forward: bool) -> NoteView {
		let h = &self.history;
		for k in 0..if forward { h.future } else { h.past } {
			let j = if forward {
				(h.cursor + 1 + k) % DEPTH
			} else {
				(h.cursor + DEPTH - k) % DEPTH
			};
			if h.lengths[j] > 0 {
				return h.views[j];
			}
		}
		self.view
	}
	fn replay(&mut self, grey: &mut [u8], forward: bool) -> Option<usize> {
		let h = &mut self.history;
		if (if forward { h.future } else { h.past }) == 0 {
			return None;
		}
		let slot = if forward {
			(h.cursor + 1) % DEPTH
		} else {
			h.cursor
		};
		let len = h.lengths[slot];
		if (len > 0 && self.view != h.views[slot]) || len + self.count > LIMIT {
			return None;
		}
		if forward {
			h.past += 1;
			h.future -= 1;
			h.cursor = slot;
		} else {
			h.past -= 1;
			h.future += 1;
			h.cursor = (slot + DEPTH - 1) % DEPTH;
		}
		#[cfg(not(test))]
		if !self.pdf {
			unsafe {
				cloud_history(forward as i32);
			}
		}
		for k in 0..len {
			let v = self.history.data[slot * PER_STROKE + if forward { k } else { len - 1 - k }];
			self.mark(
				grey,
				(v >> 6) as usize,
				(if forward { v >> 3 } else { v } & 7) as u8,
			);
		}
		Some(len)
	}
	pub fn undo(&mut self, grey: &mut [u8]) {
		self.lift();
		while self.replay(grey, false) == Some(0) {}
	}
	pub fn redo(&mut self, grey: &mut [u8]) {
		self.lift();
		while self.replay(grey, true) == Some(0) {}
	}
	pub fn lift(&mut self) {
		self.anchor = None;
		self.still = None;
		self.snapped = false;
		self.speed = 0;
		self.brush.anchor = None;
		self.brush.limited = false;
		self.last = None;
	}

	pub fn sample(&mut self, grey: &mut [u8], p: Point) {
		if !p.contact
			|| (self.side && super::screens::on_side(p.x, p.y))
			|| p.y < TOP as i32
			|| p.y >= HEIGHT as i32
			|| !(0..WIDTH as i32).contains(&p.x)
		{
			self.lift();
			return;
		}
		if self.last.is_none_or(|a| a.erase != p.erase) {
			self.layer = self.layer.wrapping_add(1);
			self.anchor = Some(p);
			self.history.start();
			self.history.views[self.history.cursor] = self.view;
		}
		let brush = super::brush::Brush::current(self.layer);
		#[cfg(test)]
		let brush = super::brush::Brush {
			tool: self.test_tool.unwrap_or(brush.tool),
			tone: self.test_tone.unwrap_or(brush.tone),
			..brush
		};
		let start = self.last.filter(|s| s.erase == p.erase).unwrap_or(p);
		#[cfg(not(test))]
		{
			let width = brush
				.stamp(p, p.pressure.into(), self.speed)
				.diameter(p.x - start.x, p.y - start.y);
			let first = self.last.is_none_or(|a| a.erase != p.erase);
			if !self.pdf {
				unsafe {
					cloud_point(
						p.x,
						p.y,
						width,
						p.pressure.into(),
						if p.erase { 9 } else { brush.tool as i32 },
						first as i32,
						brush.tone as i32,
					);
				}
			}
		}
		self.last = Some(p);
		let dx = p.x - start.x;
		let dy = p.y - start.y;
		let n = dx.abs().max(dy.abs()).max(1);
		for k in 1..=n {
			let x = start.x + dx * k / n;
			let y = start.y + dy * k / n;
			let pressure =
				start.pressure as i32 + (p.pressure as i32 - start.pressure as i32) * k / n;
			let mut tip = p;
			if brush.tool == 3 {
				for i in 0..2 {
					let a = start.tilt[i] as i32;
					tip.tilt[i] = (a + (p.tilt[i] as i32 - a) * k / n) as i16;
				}
			}
			let stamp = brush.stamp(tip, pressure, self.speed);
			let r = stamp.r;
			for row in (y - r).max(TOP as i32)..=(y + r).min(HEIGHT as i32 - 1) {
				for col in (x - r).max(0)..=(x + r).min(WIDTH as i32 - 1) {
					if self.side && super::screens::on_side(col, row) {
						continue;
					}
					let i = row as usize * WIDTH + col as usize;
					if self.pdf {
						if !(90..1530).contains(&col) || !(180..1980).contains(&row) {
							continue;
						}
						let n = ((row - 180) * 1440 + col - 90) as usize;
						if self.base[n / 8] & (1 << (n % 8)) != 0 {
							continue;
						}
					}
					let old = self.paper.logical(i, Self::wanted(grey[i]));
					let dest = if p.erase {
						0
					} else {
						brush.tone.saturating_sub(1).max(1) as u8
					};
					if old != dest && stamp.covers(col, row, col - x, row - y) {
						self.history
							.record(((i as u32) << 6) | ((dest as u32) << 3) | old as u32);
						self.mark(grey, i, dest);
					}
				}
			}
		}
	}

	// Only touch lanes in the back buffer. The last step of both checked
	// transitions is zero. One extra idle step clears the OTHER buffer.
	pub fn tick(&mut self, grey: &mut [u8], profile: &Profile, frame: &mut [u32; WORDS]) {
		let mut next = 0;
		for k in 0..self.count {
			let mut entry = self.active[k];
			let i = (entry & 0x3fffff) as usize;
			if (48..56).contains(&grey[i]) {
				let mono = (entry >> 22) as u8;
				let target = mono >> 7;
				self.color_pair[k] = 128 | ((1 - target) * 8 + target);
				entry = i as u32 | (((mono & PHASE) as u32 - 1) << 22);
				grey[i] += 8;
			}
			let v = grey[i];
			let phase = (v & PHASE) as usize;
			let x = i % WIDTH;
			let y = i / WIDTH;
			let offset = PAD + y / 2 * STRIDE + x / 4;
			self.dirty[offset / 1024] |= 1 << ((offset / 16) % 64);
			let dst = &mut frame[offset];
			let shift = ((x % 4) * 2 + y % 2) * 3;
			let mut drive = 0;
			let mut keep = true;
			let steps = if y < TOP {
				&profile.steps[..profile.len]
			} else {
				&profile.pen[..]
			};
			if (56..=63).contains(&v) {
				let pair = self.color_pair[k] as usize;

				let to = pair & 7;
				let t = (entry >> 22) as usize;
				// Use the original source and destination for the whole waveform.
				// Never truncate a pulse train when another stroke crosses it.

				let mono = pair & 128 != 0;
				// On bare paper show the fast pen stroke, then colour it from level 2.
				let preview = !mono && (2..8).contains(&pair);
				let duration = if preview {
					profile.pen.len() + profile.finish.len()
				} else if mono {
					if to == 0 { 22 } else { 11 }
				} else {
					profile.color.len()
				};
				if t < duration {
					drive = if preview {
						if t < profile.pen.len() {
							profile.pen[t].to_black
						} else {
							profile.finish[t - profile.pen.len()][to]
						}
					} else if mono {
						if to == 0 {
							profile.pen[t % 11].to_white
						} else {
							profile.pen[t].to_black
						}
					} else {
						profile.color[t][pair]
					};
					entry += 1 << 22;
					self.color_pair[next] = pair as u8;
				} else if v - 56 != to as u8 {
					self.color_pair[next] = to as u8 * 8 + (v - 56);
					entry = i as u32;
				} else {
					grey[i] = super::waveform::tag(to as u8);
					keep = false;
				}
			} else if phase <= steps.len() {
				let step = steps[phase - 1];
				drive = if v & TARGET != 0 {
					step.to_black
				} else {
					step.to_white
				};
				grey[i] = v + 1;
			} else if y >= TOP
				&& v & TARGET == 0
				&& phase <= 2 * profile.pen.len()
				&& (phase > profile.pen.len() + 1 || v & WANT == 0)
			{
				// Mode 7 erases to level 28 first. Complete 28 -> 30
				// only if no redraw is queued. Once started, finish it.
				drive = profile.pen[phase - profile.pen.len() - 1].to_white;
				grey[i] = v + 1;
			} else if (v & TARGET != 0) != (v & WANT != 0) {
				grey[i] = (v ^ TARGET) & !PHASE | 1;
			} else {
				grey[i] = v & !PHASE;
				keep = false;
			}
			// Undo may affect a pixel hidden by the sidebar. Preserve the
			// logical transition but keep that lane idle until the panel is hidden.
			if self.side && super::screens::on_side(x as i32, y as i32) {
				drive = 0;
			}
			*dst = (*dst & !(7 << shift)) | ((drive as u32) << shift);
			if keep {
				self.active[next] = if (56..=63).contains(&v) {
					entry
				} else {
					i as u32 | ((grey[i] as u32) << 22)
				};
				next += 1;
			}
		}
		self.count = next;
		// The DMA buffers are aligned to the A53 cache line size (64 B).
		// One bit per line; multiple nearby samples cost one clean.
		for (group, bits) in self.dirty.iter_mut().enumerate() {
			while *bits != 0 {
				let index = group * 1024 + bits.trailing_zeros() as usize * 16;
				clean(&frame[index]);
				*bits &= *bits - 1;
			}
		}
	}
}

#[inline]
fn clean(word: &u32) {
	#[cfg(not(test))]
	// SAFETY: this is a live word of the inactive DMA buffer. The C
	// submit function performs DSB before scheduling this frame.
	unsafe {
		core::arch::asm!("dc cvac, {}",in(reg) word,options(nostack,preserves_flags));
	}
	#[cfg(test)]
	let _ = word;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ui::waveform::TABLE_SIZE;
	include!("brush_replay.rs");
	#[test]
	fn undo_crossing_while_mono_active() {
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut ink = Ink::new();
		let i = WIDTH * TOP;
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut frame = vec![0u32; WORDS];
		for n in 0..512 {
			ink.paint(&mut g, i + n, 1);
		}
		for t in 0..50 {
			if t == 5 {
				for n in 0..512 {
					ink.paint(&mut g, i + n, 6);
				}
			}
			ink.tick(&mut g, &profile, frame.as_mut_slice().try_into().unwrap());
		}
		assert_eq!(ink.pending(), 0);
		assert!(g[i..i + 512].iter().all(|&v| v == 245));
	}
	#[test]
	fn all_tools_start_with_fast_ink_then_finish_in_color() {
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut ink = Ink::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut frames = [vec![0; WORDS], vec![0; WORDS]];
		let mut point = decode(&packet(10000, 5000, 3)).unwrap();
		for tool in 0..9 {
			for tone in 0..9 {
				ink.test_tool = Some(tool);
				ink.test_tone = Some(tone);
				point.x = 350 + tone as i32 * 100;
				point.y = 400 + tool as i32 * 110;
				ink.sample(&mut g, point);
				point.x += 32;
				ink.sample(&mut g, point);
				ink.lift();
				assert!(ink.pending() > 0, "tool {tool} tone {tone}");
				let i = (ink.active[0] & 0x3fffff) as usize;
				let (x, y) = (i % WIDTH, i / WIDTH);
				let addr = PAD + y / 2 * STRIDE + x / 4;
				let shift = ((x % 4) * 2 + y % 2) * 3;
				let id = tone.saturating_sub(1).max(1);
				let len = if id == 1 { 11 } else { 47 };
				for t in 0..=len {
					let frame = &mut frames[t % 2];
					ink.tick(&mut g, &profile, frame.as_mut_slice().try_into().unwrap());
					let expected = if t == len {
						0
					} else if t < 11 {
						profile.pen[t].to_black
					} else {
						profile.finish[t - 11][id]
					};
					assert_eq!(
						(frame[addr] >> shift) & 7,
						expected as u32,
						"tool={tool} tone={tone} phase={t}"
					);
				}
				assert_eq!(ink.pending(), 0);
				assert_eq!(g[i], super::super::waveform::tag(id as u8));
				assert!(frames.iter().all(|f| f[addr] == 0));
			}
		}
	}
	#[test]
	fn pigment_pulses_and_queued_repaint() {
		let mut p = Profile::empty();
		p.load(
			include_bytes!("../../../firmware/waveform.eink"),
			&mut vec![0; TABLE_SIZE],
		)
		.unwrap();
		let mut ink = Ink::new();
		let i = WIDTH * TOP;
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut frame = vec![0u32; WORDS];
		for id in 2..8 {
			ink.paint(&mut g, i, id);
			for t in 0..=47 {
				if t == 4 {
					ink.paint(&mut g, i, 0);
				}
				ink.tick(&mut g, &p, frame.as_mut_slice().try_into().unwrap());
				let expected = if t < 11 {
					p.pen[t].to_black
				} else {
					p.finish.get(t - 11).map_or(0, |row| row[id as usize])
				};
				assert_eq!(frame[PAD + TOP / 2 * STRIDE] & 7, expected as u32);
			}
			for t in 0..37 {
				ink.tick(&mut g, &p, frame.as_mut_slice().try_into().unwrap());
				if t < 36 {
					assert_eq!(
						frame[PAD + TOP / 2 * STRIDE] & 7,
						p.color[t][8 * id as usize] as u32
					);
				}
			}
			assert_eq!((ink.pending(), g[i]), (0, 0));
		}
	}

	fn packet(x: u16, y: u16, flags: u8) -> [u8; 42] {
		let mut b = [0u8; 42];
		b[0] = 7;
		b[1] = flags;
		b[2..4].copy_from_slice(&x.to_le_bytes());
		b[4..6].copy_from_slice(&y.to_le_bytes());
		b[6..8].copy_from_slice(&2048u16.to_le_bytes());
		b[8] = 0x80;
		b[9..11].copy_from_slice(&(-751i16).to_le_bytes());
		b[41] = b[..41].iter().copied().fold(0u8, u8::wrapping_add);
		b
	}

	#[test]
	fn native_orientation_and_valid_pen_before_pairing() {
		for (a, b, x, y) in [
			(15340, 0, 0, 0),
			(0, 0, 0, 2159),
			(0, 11180, 1619, 2159),
			(15340, 11180, 1619, 0),
		] {
			let p = decode(&packet(a, b, 3)).unwrap();
			assert_eq!(
				(p.x, p.y, p.pressure, p.tilt, p.contact, p.erase),
				(x, y, 2048, [0, -751], true, false)
			);
		}
		assert!(!decode(&packet(1, 1, 1)).unwrap().contact);
		assert!(decode(&packet(1, 1, 25)).unwrap().erase);
		assert!(!decode(&packet(65535, 65535, 0)).unwrap().contact);
	}

	#[test]
	fn ignores_partial_corrupt_touch_and_off_panel_reports() {
		let mut b = packet(7, 8, 3);
		assert!(decode(&b[..41]).is_none());
		b[11] ^= 1;
		assert!(decode(&b).is_none());
		b[0] = 0x62;
		assert!(decode(&b).is_none());
		assert!(decode(&packet(15341, 3, 3)).is_none());
		assert!(decode(&packet(0, 11181, 3)).is_none());
	}

	#[test]
	fn no_lines_across_lifts_or_tools_and_no_header_damage() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut p = decode(&packet(0, 0, 3)).unwrap();
		p.y = TOP as i32;
		ink.sample(&mut g, p);
		p.x = 50;
		ink.sample(&mut g, p);
		assert!(g[..WIDTH * TOP].iter().all(|v| *v == 0));
		assert!(
			g[WIDTH * TOP..WIDTH * TOP + 51]
				.iter()
				.all(|v| *v & WANT != 0)
		);
		ink.lift();
		p.x = 100;
		ink.sample(&mut g, p);
		assert_eq!(g[WIDTH * TOP + 75], 0);
		p.erase = true;
		p.x = 1;
		ink.sample(&mut g, p);
		assert_eq!(g[WIDTH * TOP] & WANT, 0);
		assert_ne!(g[WIDTH * TOP + 30] & WANT, 0);
	}

	#[test]
	fn overlapping_strokes_preserve_every_pulse_and_clear_both_buffers() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut buffers = [vec![0u32; WORDS], vec![0; WORDS]];
		ink.reset(&mut g);
		for n in 0..80 {
			if n == 0 {
				ink.pixel(&mut g, 0, true);
			}
			if n == 1 {
				ink.pixel(&mut g, WIDTH + 3, true);
			}
			if n == 2 {
				ink.pixel(&mut g, 0, false);
			}
			let frame = &mut buffers[n % 2];
			ink.tick(&mut g, &profile, frame.as_mut_slice().try_into().unwrap());
			let black = |i: usize| {
				if i < 36 {
					profile.steps[i].to_black as u32
				} else {
					0
				}
			};
			let first = if (37..73).contains(&n) {
				profile.steps[n - 37].to_white as u32
			} else {
				black(n)
			};
			assert_eq!(frame[PAD], first | (black(n.wrapping_sub(1)) << 21));
		}
		assert!(!ink.busy());
		assert!(buffers.iter().flatten().all(|v| *v == 0));
		assert_eq!((g[0], g[WIDTH + 3], ink.overflow), (0, 192, 0));
	}

	#[test]
	fn separate_paper_and_header_drives_and_repeat_erase() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut buffers = [vec![0u32; WORDS], vec![0u32; WORDS]];
		let i = TOP * WIDTH;
		let offset = PAD + TOP / 2 * STRIDE;
		ink.pixel(&mut g, 0, true);
		ink.pixel(&mut g, i, true);
		for n in 0..40 {
			if n == 1 {
				ink.pixel(&mut g, i, false);
			}
			if n == 15 {
				ink.pixel(&mut g, i, true);
			}
			let frame = &mut buffers[n % 2];
			ink.tick(&mut g, &profile, frame.as_mut_slice().try_into().unwrap());
			let want = match n {
				0..=9 | 24..=33 => 6,
				12..=21 => 1,
				_ => 0,
			};
			assert_eq!(frame[offset], want, "paper at frame {n}");
			assert_eq!(
				frame[PAD],
				if n < 36 {
					profile.steps[n].to_black as u32
				} else {
					0
				}
			);
		}
		assert_eq!(g[i], TARGET | WANT);
		assert!(!ink.busy());
		assert!(buffers.iter().flatten().all(|v| *v == 0));
	}

	#[test]
	fn pressure_changes_width_during_one_unbroken_stroke() {
		let mut ink = Ink::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut seq = 0;
		for (k, force) in [80u16, 80, 4000, 4000, 80, 80].into_iter().enumerate() {
			let mut b = packet(7500, 1000 + k as u16 * 1000, 3);
			b[6..8].copy_from_slice(&force.to_le_bytes());
			b[41] = b[..41].iter().copied().fold(0u8, u8::wrapping_add);
			let (p, changed) = ink
				.report(&mut g, &mut seq, 1 + k as u32, &b, k as u32 * 16000)
				.unwrap();
			assert!(changed);
			assert_eq!(p.pressure, force);
		}
		let width = |x: usize| {
			g.chunks_exact(WIDTH)
				.filter(|row| row[x] & WANT != 0)
				.count()
		};
		assert_eq!((width(220), width(510), width(800)), (3, 15, 3));
	}

	#[test]
	fn erase_to_paper_finishes_both_transitions_without_touching_neighbors() {
		let mut ink = Ink::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		let i = TOP * WIDTH;
		let offset = PAD + TOP / 2 * STRIDE;
		g[i] = TARGET | WANT;
		g[i + 1] = TARGET | WANT;
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut buffers = [vec![0u32; WORDS], vec![0u32; WORDS]];
		ink.pixel(&mut g, i, false);
		for n in 0..23 {
			let frame = &mut buffers[n % 2];
			ink.tick(&mut g, &profile, frame.as_mut_slice().try_into().unwrap());
			assert_eq!(frame[offset], u32::from(n < 10 || (11..21).contains(&n)));
		}
		assert_eq!((g[i], g[i + 1]), (0, TARGET | WANT));
		assert!(!ink.busy());
		assert!(buffers.iter().flatten().all(|v| *v == 0));
	}

	#[test]
	fn stale_high_pressure_is_bounded_only_while_moving() {
		let mut ink = Ink::new();
		let mut p = decode(&packet(7500, 400, 3)).unwrap();
		let start = u32::MAX - 1000;
		p.pressure = 3800;
		let t = |ms| start.wrapping_add(ms * MS);
		assert_eq!(ink.brush.width_input(p, t(0)), 3800);
		assert_eq!(ink.brush.width_input(p, t(110)), 3800);
		p.x += 20;
		assert_eq!(ink.brush.width_input(p, t(144)), 2924);
		p.x += 20;
		assert_eq!(ink.brush.width_input(p, t(205)), 2048);
		assert_eq!(ink.held_force(), (1, 205, 3800));
		p.pressure = 420;
		assert_eq!(ink.brush.width_input(p, t(206)), 420);
		p.pressure = 3900;
		for i in 1..=15 {
			p.x += 10;
			p.tilt[0] += 1;
			assert_eq!(ink.brush.width_input(p, t(206 + i * 30)), 3900);
		}
		ink.lift();
		p.x += 60;
		assert_eq!(ink.brush.width_input(p, t(1200)), 3900);
		assert_eq!(ink.held_force().0, 1);
	}

	#[test]
	fn separate_taps_despite_stale_contact_and_pressure() {
		let mut ink = Ink::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut seq = 0;
		let mut y = 0;
		for (k, (x, signal, down)) in [
			(1000, 86, true),
			(1050, 54, false),
			(1150, 72, false),
			(1200, 83, true),
			(1270, 65, false),
			(1350, 51, false),
			(1400, 82, true),
		]
		.into_iter()
		.enumerate()
		{
			let mut b = packet(7500, x, 3);
			b[13] = signal;
			b[41] = b[..41].iter().copied().fold(0u8, u8::wrapping_add);
			let (p, _) = ink
				.report(&mut g, &mut seq, 1 + k as u32, &b, k as u32 * 16000)
				.unwrap();
			assert_eq!(p.contact, down);
			y = p.y as usize;
		}
		for x in [145, 174, 203] {
			assert_ne!(g[y * WIDTH + x] & WANT, 0);
		}
		for x in [160, 188] {
			assert_eq!(g[y * WIDTH + x], 0);
		}
		assert_eq!((ink.early_lifts, ink.rejected), (2, 4));
		let mut eraser = packet(7500, 1400, 25);
		eraser[13] = 40;
		eraser[41] = eraser[..41].iter().copied().fold(0u8, u8::wrapping_add);
		assert!(
			ink.report(&mut g, &mut seq, 8, &eraser, 128000)
				.unwrap()
				.0
				.contact
		);
	}

	#[test]
	fn queue_gap_does_not_join_new_contact_and_duplicates_not_timed() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut seq = 0;
		let a = packet(7000, 100, 3);
		assert!(ink.report(&mut g, &mut seq, 1, &a, 0).unwrap().1);
		assert!(!ink.report(&mut g, &mut seq, 2, &a, 16000).unwrap().1);
		let b = packet(7000, 11180, 3);
		let p = ink.report(&mut g, &mut seq, 4, &b, 32000).unwrap().0;
		assert_eq!(g[p.y as usize * WIDTH + WIDTH / 2], 0);
		assert_eq!(seq, 4);
	}

	#[test]
	fn full_list_is_counted_and_does_not_corrupt_neighbours() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		for i in 0..=LIMIT {
			ink.pixel(&mut g, i, true);
		}
		assert_eq!((ink.pending(), ink.overflow, g[LIMIT]), (LIMIT, 1, 0));
		ink.pixel(&mut g, 0, false);
		assert_eq!(g[0] & WANT, 0);
	}

	#[test]
	fn approach_warms_once_and_lift_does_not_retrigger() {
		let mut a = Approach::default();
		let hover = decode(&packet(100, 50, 1)).unwrap();
		let touched = decode(&packet(100, 50, 3)).unwrap();
		let far = decode(&packet(65535, 65535, 0)).unwrap();
		a.observe(hover, false, 10);
		assert_eq!(a.remaining(40), 870);
		a.observe(hover, false, 910);
		assert_eq!(a.remaining(910), 0);
		a.observe(touched, true, 920);
		a.observe(touched, false, 1020);
		a.observe(hover, false, 1300);
		assert_eq!(a.remaining(1300), 520);
		assert_eq!(a.remaining(1820), 0);
		a.observe(far, false, 1850);
		a.observe(hover, false, 1860);
		assert_eq!(a.remaining(1860), 900);
		a.observe(far, false, 1870);
		assert_eq!(a.remaining(1870), 0);
	}
	#[test]
	fn erase_after_modal_refresh() {
		let mut ink = Ink::new();
		let mut grey = [255, 0];
		Ink::restore_pixels(&mut grey);
		assert_eq!(grey, [TARGET | WANT, 0]);
		ink.pixel(&mut grey, 0, false);
		assert_eq!(ink.pending(), 1);
		assert_eq!(grey[0], 1);
	}
	#[test]
	fn pdf_eraser_protects_source_and_outside() {
		let mut ink = Ink::new();
		ink.pdf = true;
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut p = decode(&packet(10000, 5000, 3)).unwrap();
		p.x = 91;
		p.y = 400;
		p.erase = true;
		let i = 400 * WIDTH + 91;
		let n = (400 - 180) * 1440 + 1;
		ink.base[n / 8] |= 1 << (n % 8);
		g[i - 2..=i + 1].fill(TARGET | WANT);
		ink.sample(&mut g, p);
		assert_eq!(g[i - 2], TARGET | WANT);
		assert_eq!(g[i], TARGET | WANT);
		assert_eq!(g[i + 1] & WANT, 0);
		ink.undo(&mut g);
		assert_ne!(g[i + 1] & WANT, 0);
	}
	#[test]
	fn colors_and_eraser_reverse_in_order() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let i = WIDTH * TOP;
		let mut profile = Profile::empty();
		profile
			.load(
				include_bytes!("../../../firmware/waveform.eink"),
				&mut vec![0; TABLE_SIZE],
			)
			.unwrap();
		let mut frame = vec![0; WORDS];
		let mut settle = |pen: &mut Ink, grey: &mut [u8]| {
			for _ in 0..100 {
				if !pen.busy() {
					return;
				}
				pen.tick(grey, &profile, frame.as_mut_slice().try_into().unwrap());
			}
			panic!("transition failed to finish");
		};
		for id in [4, 6, 0] {
			ink.history.start();
			ink.history
				.record(((i as u32) << 6) | (id << 3) | Ink::wanted(g[i]) as u32);
			ink.paint(&mut g, i, id as u8);
			settle(&mut ink, &mut g);
		}
		for expected in [245, 243, 0] {
			ink.undo(&mut g);
			settle(&mut ink, &mut g);
			assert_eq!(g[i], expected);
		}
		for expected in [243, 245, 0] {
			ink.redo(&mut g);
			settle(&mut ink, &mut g);
			assert_eq!(g[i], expected);
		}
	}
	#[test]
	fn twenty_strokes_wrap_branch_and_clear() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut p = decode(&packet(10000, 5000, 3)).unwrap();
		let start = p.y as usize * WIDTH + 200;
		for n in 0..23 {
			p.x = 200 + n * 40;
			ink.sample(&mut g, p);
			ink.lift();
		}
		for n in (3..23).rev() {
			ink.undo(&mut g);
			assert_eq!(Ink::wanted(g[start + n * 40]), 0);
		}
		ink.undo(&mut g);
		assert_eq!(Ink::wanted(g[start + 80]), 1);
		for n in 3..23 {
			ink.redo(&mut g);
			assert_eq!(Ink::wanted(g[start + n * 40]), 1);
		}
		ink.undo(&mut g);
		ink.undo(&mut g);
		p.x = 1300;
		ink.sample(&mut g, p);
		ink.lift();
		ink.redo(&mut g);
		assert_eq!(Ink::wanted(g[start + 21 * 40]), 0);
		ink.reset(&mut g);
		assert_eq!((ink.history.past, ink.history.future), (0, 0));
	}
	#[test]
	fn note_history_returns_to_exact_camera() {
		let mut ink = Ink::new();
		let mut g = vec![0; WIDTH * HEIGHT];
		let p = decode(&packet(10000, 5000, 3)).unwrap();
		let i = p.y as usize * WIDTH + p.x as usize;
		ink.sample(&mut g, p);
		ink.lift();
		let other = NoteView {
			x: -4000000,
			y: 8000000,
			step: 128,
			reserved: 0,
		};
		ink.view = other;
		assert_eq!(ink.history_view(false), NoteView::ORIGIN);
		ink.undo(&mut g);
		assert_eq!(ink.history.past, 1);
		ink.view = ink.history_view(false);
		ink.undo(&mut g);
		assert_eq!(g[i] & WANT, 0);
		ink.view = other;
		assert_eq!(ink.history_view(true), NoteView::ORIGIN);
		ink.view = ink.history_view(true);
		ink.redo(&mut g);
		assert_eq!(g[i] & WANT, WANT);
	}
	#[test]
	fn undo_redo_keeps_prior_ink() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		let mut p = decode(&packet(10000, 5000, 3)).unwrap();
		let i = p.y as usize * WIDTH + p.x as usize;
		ink.sample(&mut g, p);
		ink.lift();
		p.x += 16;
		ink.sample(&mut g, p);
		ink.lift();
		ink.undo(&mut g);
		assert_eq!(g[i] & WANT, WANT);
		assert_eq!(g[i + 16] & WANT, 0);
		ink.redo(&mut g);
		assert_eq!(g[i + 16] & WANT, WANT);
		p.erase = true;
		ink.sample(&mut g, p);
		ink.lift();
		ink.undo(&mut g);
		assert_eq!(g[i + 16] & WANT, WANT);
	}
	#[test]
	fn straighten_after_hold_only() {
		let mut g = vec![0; WIDTH * HEIGHT];
		let mut ink = Ink::new();
		ink.force_snap = true;
		let mut previous = 0;
		let middle = packet(9600, 6000, 3);
		let mid = decode(&middle).unwrap();
		let i = mid.y as usize * WIDTH + mid.x as usize;
		let end = packet(10000, 7000, 3);
		for (n, data) in [packet(10000, 5000, 3), middle, end, end]
			.iter()
			.enumerate()
		{
			ink.report(
				&mut g,
				&mut previous,
				n as u32 + 1,
				data,
				n as u32 * 100 * MS,
			);
		}
		assert_eq!(g[i] & WANT, WANT);
		ink.report(&mut g, &mut previous, 5, &end, 700 * MS);
		assert_eq!(g[i] & WANT, 0);
		let start = decode(&end).unwrap();
		assert_eq!(g[start.y as usize * WIDTH + mid.x as usize] & WANT, WANT);
		assert!(ink.snapped);
	}
}
