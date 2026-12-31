// Fixed-width, versioned byte layout. Never serialize Rust pointers, padding
// or transient indices from the cloud catalog.
use super::*;
pub const SIZE: usize = 16384;
pub const RECORD: usize = 128;
pub const FIRST: usize = 4096;
pub const ROW: usize = 80;
pub const TASKS: usize = 256;
pub const END: usize = TASKS + 48 * ROW;
pub const NAMES: [&str; 6] = [
	"Personal", "Work", "Study", "Reading", "Creative", "Minimal",
];
pub const PRESETS: [&[u8]; 6] = [
	&[0, 1, 3, 5, 6, 4],
	&[0, 1, 3, 5, 4, 6],
	&[2, 5, 3, 1, 0],
	&[2, 4, 5],
	&[0, 5, 6, 4],
	&[0, 5],
];
#[cfg(not(test))]
unsafe extern "C" {
	fn workspace_load(dst: *mut u8, n: usize) -> i32;
	fn workspace_save(src: *const u8, n: usize) -> i32;
	fn workspace_id(i: u32, dst: *mut u8) -> i32;
}
pub fn id(i: u32) -> Option<[u8; 64]> {
	let mut key = [0; 64];
	#[cfg(not(test))]
	if unsafe { workspace_id(i, key.as_mut_ptr()) } == 0 {
		return None;
	}
	#[cfg(test)]
	key[..4].copy_from_slice(&(i + 1).to_le_bytes());
	Some(key)
}
pub fn num(a: &[u8], i: usize) -> u32 {
	u32::from_le_bytes(a[i..i + 4].try_into().unwrap())
}
pub fn put(a: &mut [u8], i: usize, n: u32) {
	a[i..i + 4].copy_from_slice(&n.to_le_bytes())
}
pub fn raw(a: &[u8]) -> &str {
	core::str::from_utf8(a.split(|x| *x == 0).next().unwrap_or_default()).unwrap_or("")
}
impl Shell {
	pub fn load(&mut self) {
		if self.loaded {
			return;
		}
		self.loaded = true;
		#[cfg(not(test))]
		let rc = unsafe { workspace_load(self.data.as_mut_ptr(), SIZE) };
		#[cfg(test)]
		let rc = 0;
		if rc == 1
			&& &self.data[..4] == b"ZUI1"
			&& self.data[4] < 5
			&& self.data[5] < 6
			&& (0..6).all(|p| {
				let mut bits = 0;
				for &b in &self.data[16 + 8 * p..24 + 8 * p] {
					bits |= 1 << (b & 7);
				}
				bits == 255
			}) {
			// Upgrade only the untouched original Personal preset.
			if self.data[9] == 0 && self.data[16..24] == [8, 9, 10, 11, 12, 13, 14, 79] {
				self.preset(0);
			}
			self.data[9] = 1;

			return;
		}
		self.failed = rc != 0;
		self.data.fill(0);
		self.data[..4].copy_from_slice(b"ZUI1");
		self.data[6] = 3;
		self.data[9] = 1;
		for p in 0..6 {
			self.preset(p);
		}
	}
	pub fn save(&mut self) {
		if cfg!(feature = "ui-audit") {
			return;
		}
		#[cfg(not(test))]
		if !self.failed {
			self.failed = unsafe { workspace_save(self.data.as_ptr(), SIZE) } < 0;
		}
	}
	pub fn preset(&mut self, p: usize) {
		self.data[16 + p * 8..24 + p * 8].copy_from_slice(&preset_row(p));
	}
	pub fn pos(&self, key: &[u8; 64]) -> Option<usize> {
		(FIRST..SIZE)
			.step_by(RECORD)
			.find(|&k| self.data[k..k + 64] == *key)
	}
	pub fn remember(&mut self, i: u32, page: u32, total: u32) {
		if total == 0 || page >= total {
			return;
		}
		let Some(key) = id(i) else { return };
		let old = self.pos(&key);
		if old == Some(FIRST)
			&& num(&self.data, FIRST + 64) == page
			&& num(&self.data, FIRST + 68) == total
		{
			return;
		}
		let Some(offset) =
			old.or_else(|| (FIRST..SIZE).step_by(RECORD).find(|&k| self.data[k] == 0))
		else {
			self.full = true;
			return;
		};
		self.data[FIRST..offset + RECORD].rotate_right(RECORD);
		self.data[FIRST..FIRST + 64].copy_from_slice(&key);
		put(&mut self.data, FIRST + 64, page);
		put(&mut self.data, FIRST + 68, total);
		self.save();
	}
	pub fn progress(&self, i: u32) -> (u32, u32) {
		if let Some(k) = id(i).and_then(|v| self.pos(&v)) {
			(num(&self.data, k + 64), num(&self.data, k + 68))
		} else {
			(0, 0)
		}
	}
	pub fn bookmark(&mut self, i: u32, page: u32) {
		let Some(k) = id(i).and_then(|v| self.pos(&v)) else {
			return;
		};
		let a = &mut self.data[k + 72..k + 124];
		let target = page + 1;
		if let Some(j) = (0..52).step_by(4).find(|&j| num(a, j) == target) {
			put(a, j, 0)
		} else if let Some(j) = (0..52).step_by(4).find(|&j| num(a, j) == 0) {
			put(a, j, target)
		} else {
			self.full = true;
			return;
		}
		self.save()
	}
}
impl Shell {
	pub fn grid(&self) -> bool {
		self.data[12] == 0 || self.data[7] != 0
	}
	pub fn toggle_grid(&mut self) {
		self.data[7] = u8::from(!self.grid());
		self.data[12] = 1;
		self.save()
	}
	pub fn tag(&self, i: u32) -> usize {
		id(i)
			.and_then(|v| self.pos(&v))
			.map_or(0, |k| self.data[k + 124] as usize % 5)
	}
	pub fn set_tag(&mut self, i: u32, tag: usize) {
		let Some(key) = id(i) else { return };
		let Some(k) = self
			.pos(&key)
			.or_else(|| (FIRST..SIZE).step_by(RECORD).find(|&k| self.data[k] == 0))
		else {
			self.full = true;
			return;
		};
		self.data[k..k + 64].copy_from_slice(&key);
		self.data[k + 124] = (tag % 5) as u8;
		self.save()
	}
}

pub(super) fn preset_row(p: usize) -> [u8; 8] {
	let mut row = [0; 8];
	let mut n = 0;
	for &i in PRESETS[p] {
		row[n] = i | 8;
		n += 1;
	}
	for i in 0..8 {
		if !PRESETS[p].contains(&i) {
			row[n] = i | 8 | 64;
			n += 1;
		}
	}
	row
}
