//! Decoder for the embedded GAL3_AAB0CF waveform. The raw table uses
//! (destination << 5) | source. The stock renderer transposes that table
//! when it packs five consecutive three-bit drives into a u16.
//! Keep raw ordering here. The page uses levels 0/30, the pen uses 2/28.

pub const BAND: usize = 3;
pub const MAX_FRAMES: usize = 192;
pub const TABLE_SIZE: usize = 553_002;
const CELLS: usize = 32 * 32;
const WHITE: usize = 30;
const BLACK: usize = 0;
const PEN_INK: usize = 2;
const PEN_PAPER: usize = 28;
const PEN_STEPS: usize = 11;

// The nibble map and the second permutation are separate in both stock
// implementations. Zero is idle. C is active and F is idle.
const MAP: [u8; 16] = [0, 8, 10, 12, 0, 0, 0, 0, 0, 0, 0, 0, 2, 4, 6, 0];
const DRIVE: [u8; 8] = [0, 1, 3, 2, 5, 4, 6, 7];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
	Container,
	Packing,
	Table,
	Stream,
	Profile,
}

// One row per time step. A drive is the three-bit value for one point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
	pub to_black: u8,
	pub to_white: u8,
}

pub const LEVELS: [usize; 8] = [30, 0, 6, 10, 14, 18, 22, 26];
pub const fn pigment(v: u8) -> u8 {
	match v {
		241..=246 => v - 239,
		_ => v >> 7,
	}
}
pub const fn tag(i: u8) -> u8 {
	match i {
		0 => 0,
		1 => 192,
		_ => 239 + i,
	}
}
pub struct Profile {
	pub color: [[u8; 64]; 36],
	pub finish: [[u8; 8]; 36],
	pub note_exit: [[u8; 64]; 91],
	pub highlight_exit: [[u8; 64]; 102],
	pub wash: usize,
	pub settle: usize,
	pub len: usize,
	pub steps: [Step; MAX_FRAMES],
	pub pen: [Step; PEN_STEPS],
}

impl Profile {
	pub const fn empty() -> Self {
		Self {
			color: [[0; 64]; 36],
			finish: [[0; 8]; 36],
			note_exit: [[0; 64]; 91],
			highlight_exit: [[0; 64]; 102],
			wash: 0,
			settle: 0,
			len: 0,
			steps: [Step {
				to_black: 0,
				to_white: 0,
			}; MAX_FRAMES],
			pen: [Step {
				to_black: 0,
				to_white: 0,
			}; PEN_STEPS],
		}
	}

	/// Validate every cell of INIT before enabling voltages. The splash
	/// is formed by masking the white part of INIT, as in cumulus_splash.c.
	/// Mode 1 then moves only points that changed since the last picture.
	pub fn load(&mut self, packed: &[u8], table: &mut [u8]) -> Result<(), Error> {
		self.len = 0;
		let table = unpack(packed, table)?;
		let init = decode(table, 0, BAND, |index, drive| {
			let want = match index / CELLS {
				0..80 => 6,
				80..160 => 1,
				160 => 0,
				_ => return Err(Error::Profile),
			};
			if drive != want {
				return Err(Error::Profile);
			}
			Ok(())
		})?;
		if init != 161 {
			return Err(Error::Profile);
		}
		self.wash = 80;
		self.settle = 80;
		let len = decode(table, 1, BAND, |index, drive| {
			let phase = index / CELLS;
			if phase >= 36 {
				return Err(Error::Profile);
			}
			if let Some(dst) = LEVELS.iter().position(|&n| n == index % CELLS / 32) {
				if index % 32 == PEN_INK {
					self.finish[phase][dst] = drive;
				}
				if let Some(src) = LEVELS.iter().position(|&n| n == index % 32) {
					self.color[phase][src * 8 + dst] = drive;
				}
			}
			let step = &mut self.steps[phase];
			match (index % CELLS / 32, index % 32) {
				(WHITE, WHITE) | (BLACK, BLACK) if drive != 0 => return Err(Error::Profile),
				(BLACK, WHITE) => step.to_black = drive,
				(WHITE, BLACK) => step.to_white = drive,
				_ => {}
			}
			Ok(())
		})?;
		// Pin the panel lot and temperature band used in this prototype.
		// Do not substitute pulses if a different file reaches the image.
		let ink = b"665555566066665555555555556666666660";
		let paper = b"112222221221112111111121112222123320";
		if len != ink.len()
			|| (2..8)
				.any(|id| self.finish[35][id] != 0 || self.finish.iter().all(|row| row[id] == 0))
			|| (0..64).any(|k| {
				self.color[35][k] != 0 || self.color.iter().any(|r| r[k] != 0) == (k / 8 == k % 8)
			}) || (0..len).any(|i| {
			let step = self.steps[i];
			step.to_black != ink[i] - b'0' || step.to_white != paper[i] - b'0'
		}) {
			return Err(Error::Profile);
		}
		// On leaving a note, use complete mode 2 sequences for chromatic
		// ink returning to white. Other lanes finish mode 1 and then idle.
		self.note_exit.fill([0; 64]);
		self.note_exit[..36].copy_from_slice(&self.color);
		let mut black_to_pen_paper = [0u8; 91];
		let count = decode(table, 2, BAND, |idx, drive| {
			if idx % CELLS == PEN_PAPER * 32 + BLACK {
				*black_to_pen_paper
					.get_mut(idx / CELLS)
					.ok_or(Error::Profile)? = drive;
			}
			if idx % CELLS / 32 == WHITE
				&& let Some(src) = LEVELS.iter().position(|&n| n == idx % 32)
				&& src >= 2
			{
				self.note_exit.get_mut(idx / CELLS).ok_or(Error::Profile)?[src * 8] = drive;
			}
			Ok(())
		})?;
		if count != 91
			|| self.note_exit[90] != [0; 64]
			|| (2..8).any(|src| self.note_exit.iter().all(|row| row[src * 8] == 0))
		{
			return Err(Error::Profile);
		}
		// In mode 7 the ordinary 30 -> 0 transition is all idle.
		// Validate the initial paper and both repeatable pen transitions
		// before allowing *any* display transfer. Never trim a waveform.
		let count = decode(table, 7, BAND, |index, drive| {
			let phase = index / CELLS;
			let step = self.pen.get_mut(phase).ok_or(Error::Profile)?;
			let on = u8::from(phase < PEN_STEPS - 1);
			match (index % CELLS / 32, index % 32) {
				(PEN_INK, WHITE | PEN_PAPER) if drive == 6 * on => step.to_black = drive,
				(PEN_PAPER, PEN_INK) | (WHITE, PEN_PAPER) if drive == on => step.to_white = drive,
				(PEN_INK, WHITE | PEN_PAPER) | (PEN_PAPER, PEN_INK) | (WHITE, PEN_PAPER) => {
					return Err(Error::Profile);
				}
				_ => {}
			}
			Ok(())
		})?;
		if count != PEN_STEPS {
			return Err(Error::Profile);
		}
		// Mode 2 has the same 0 -> 30 command as mode 1. For a dense
		// stippled page take the two complete transitions via pen paper.
		if black_to_pen_paper[90] != 0 || black_to_pen_paper.iter().all(|&d| d == 0) {
			return Err(Error::Profile);
		}
		self.highlight_exit[..91].copy_from_slice(&self.note_exit);
		for (row, d) in self.highlight_exit.iter_mut().zip(black_to_pen_paper) {
			row[8] = d;
		}
		for (row, step) in self.highlight_exit[91..].iter_mut().zip(self.pen) {
			row[8] = step.to_white;
		}
		self.len = len;
		Ok(())
	}
}

fn unpack<'a>(file: &[u8], out: &'a mut [u8]) -> Result<&'a [u8], Error> {
	let header = file.get(..16).ok_or(Error::Container)?;
	let payload = u32::from_be_bytes(core::array::from_fn(|i| header[i] ^ 8)) as usize;
	if header[9] ^ 8 != 2 || payload != file.len() - 16 || !matches!(payload % 4, 0 | 3) {
		return Err(Error::Container);
	}
	let mut pos = 0;
	for token in file[16..].chunks(4) {
		let distance = u16::from_le_bytes([token[0] ^ 8, token[1] ^ 8]) as usize;
		let count = (token[2] ^ 8) as usize;
		if pos + count >= out.len() || (count > 0 && (distance == 0 || distance > pos)) {
			return Err(Error::Packing);
		}
		for _ in 0..count {
			out[pos] = out[pos - distance];
			pos += 1;
		}
		out[pos] = token.get(3).map_or(0, |v| v ^ 8);
		pos += 1;
	}
	let t = &out[..pos];
	if t.len() != TABLE_SIZE
		|| t.get(0x30..0x3a) != Some(&[0, 7, 13, 18, 22, 28, 33, 38, 43, 50][..])
		|| t.get(0x3c..0x47) != Some(b"GAL3_AAB0CF")
		|| t[0x24] != 5
		|| t[0x28..0x2a] != [0xff, 0xfc]
	{
		return Err(Error::Table);
	}
	Ok(t)
}

fn offset(t: &[u8], at: usize) -> Result<usize, Error> {
	let p = t.get(at..at + 4).ok_or(Error::Table)?;
	Ok(u32::from_le_bytes([p[0], p[1], p[2], 0]) as usize)
}

fn decode(
	t: &[u8],
	mode: usize,
	band: usize,
	mut emit: impl FnMut(usize, u8) -> Result<(), Error>,
) -> Result<usize, Error> {
	if mode > t[0x25] as usize || band > t[0x26] as usize {
		return Err(Error::Table);
	}
	let bands = offset(t, offset(t, 0x20)? + mode * 4)?;
	let start = offset(t, bands + band * 4)?;
	let mut bytes = t.get(start..).ok_or(Error::Stream)?.iter().copied();
	let mut index = 0;
	let mut pair = |v: u8| {
		if index >= CELLS * MAX_FRAMES {
			return Err(Error::Stream);
		}
		for nibble in [v & 15, v >> 4] {
			let code = MAP[nibble as usize];
			emit(index, DRIVE[(code >> 1) as usize])?;
			index += 1;
		}
		Ok(())
	};
	loop {
		match bytes.next().ok_or(Error::Stream)? {
			0xff => break,
			0xfc => loop {
				let v = bytes.next().ok_or(Error::Stream)?;
				if v == 0xfc {
					break;
				}
				pair(v)?;
			},
			value => {
				for _ in 0..=bytes.next().ok_or(Error::Stream)? {
					pair(value)?;
				}
			}
		}
	}
	if index == 0 || index % CELLS != 0 {
		return Err(Error::Stream);
	}
	Ok(index / CELLS)
}

#[cfg(test)]
mod tests {
	use super::*;
	const FILE: &[u8] = include_bytes!("../../../firmware/waveform.eink");

	#[test]
	fn embedded_table_uses_the_same_decoder_as_the_device() {
		let mut work = vec![0; TABLE_SIZE];
		let t = unpack(FILE, &mut work).unwrap();
		assert_eq!(t.len(), TABLE_SIZE);
		assert_eq!(&t[0x30..0x3a], &[0, 7, 13, 18, 22, 28, 33, 38, 43, 50]);
		for (mode, count) in [(0, 161), (1, 36), (2, 91), (6, 134)] {
			assert_eq!(decode(t, mode, BAND, |_, _| Ok(())), Ok(count));
		}
	}

	#[test]
	fn init_uses_ink_paper_and_idle_in_order() {
		let mut work = vec![0; TABLE_SIZE];
		let t = unpack(FILE, &mut work).unwrap();
		let mut counts = [0; 8];
		decode(t, 0, BAND, |i, d| {
			counts[d as usize] += 1;
			assert_eq!(
				d,
				if i < 80 * 1024 {
					6
				} else if i < 160 * 1024 {
					1
				} else {
					0
				}
			);
			Ok(())
		})
		.unwrap();
		assert_eq!(counts, [1024, 81920, 0, 0, 0, 0, 81920, 0]);
	}

	#[test]
	fn fast_black_white_transitions_match_reference_sequences() {
		let mut p = Profile::empty();
		p.load(FILE, &mut vec![0; TABLE_SIZE]).unwrap();
		let ink = b"665555566066665555555555556666666660";
		let paper = b"112222221221112111111121112222123320";
		assert_eq!(p.len, ink.len());
		for i in 0..p.len {
			assert_eq!(
				p.steps[i],
				Step {
					to_black: ink[i] - b'0',
					to_white: paper[i] - b'0'
				},
				"frame {i}"
			);
		}
	}

	#[test]
	fn bad_length_distance_and_overflow_fail_closed() {
		let mut out = vec![0; TABLE_SIZE];
		assert_eq!(
			unpack(&FILE[..FILE.len() - 1], &mut out),
			Err(Error::Container)
		);
		assert_eq!(
			unpack(FILE, &mut out[..TABLE_SIZE - 1]),
			Err(Error::Packing)
		);
		let mut bad = FILE.to_vec();
		bad[16..19].copy_from_slice(&[8, 8, 9]);
		assert_eq!(unpack(&bad, &mut out), Err(Error::Packing));
	}

	#[test]
	fn dropped_terminator_is_an_error() {
		let mut work = vec![0; TABLE_SIZE];
		let t = unpack(FILE, &mut work).unwrap();
		let pos = offset(t, offset(t, 0x68).unwrap() + 4 * BAND).unwrap();
		assert_eq!(
			decode(&t[..pos + 3], 0, BAND, |_, _| Ok(())),
			Err(Error::Stream)
		);
	}
}
