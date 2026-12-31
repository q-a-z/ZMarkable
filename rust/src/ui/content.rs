//! Immutable boot paper, replaceable layouts. Only the display owner commits.
mod update;
pub use update::{catalog, pending, poll, resolve};
const BANK: usize = 320 * 1024;
fn word(b: &[u8]) -> usize {
	u16::from_le_bytes([b[0], b[1]]) as usize
}
fn long(b: &[u8]) -> u32 {
	u32::from_le_bytes(b[..4].try_into().unwrap())
}
fn header(b: &[u8]) -> (u32, usize) {
	if b.len() < 16 || &b[..4] != b"ZMP1" || long(&b[8..]) as usize > BANK - 16 {
		return (0, 0);
	}
	(long(&b[4..]), 16 + long(&b[8..]) as usize)
}
fn crc32<'a>(input: impl Iterator<Item = &'a u8>) -> u32 {
	let mut crc = !0u32;
	for &x in input {
		crc ^= x as u32;
		for _ in 0..8 {
			crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
		}
	}
	!crc
}
fn valid(b: &[u8]) -> bool {
	let (seq, n) = header(b);
	if seq == 0 || n != b.len() || n < 20 {
		return false;
	}
	if crc32(b[..12].iter().chain(&b[16..])) != long(&b[12..]) {
		return false;
	}
	let count = word(&b[16..]);
	let rows = word(&b[18..]);
	let paths = 20 + 32 * count + 64 * rows;
	if !(2..=255).contains(&count) || rows > 1024 || paths > n {
		return false;
	}
	let mut off = 0;
	for (i, p) in b[20..20 + 32 * count].chunks_exact(32).enumerate() {
		let pitch = word(&p[4..]);
		let len = word(&p[6..]) * 8;
		if p[0] > 3
			|| p[1] > 1
			|| !(1..=15).contains(&p[2])
			|| !(1..=20).contains(&p[3])
			|| !p[12..12 + p[3] as usize]
				.iter()
				.all(|c| (32..127).contains(c))
			|| (p[0] != 0 && (!(24..=512).contains(&pitch) || len > 0))
			|| (i < 2 && (p[0] != 0 || len > 0 || p[1] != i as u8 || p[2] != 15))
			|| long(&p[8..]) as usize != off
			|| paths + off + len > n
		{
			return false;
		}
		let (w, h) = if p[1] == 1 {
			(1976, 1620)
		} else {
			(1620, 1976)
		};
		let mut cost = 0usize;
		for line in b[paths + off..paths + off + len].chunks_exact(8) {
			let (x, y, a, d) = (
				word(line),
				word(&line[2..]),
				word(&line[4..]),
				word(&line[6..]),
			);
			if x > w || a > w || y > h || d > h {
				return false;
			}
			cost += x.abs_diff(a).max(y.abs_diff(d)) + 1;
		}
		if cost > 2_000_000 {
			return false;
		}
		off += len;
	}
	let ui = &b[20 + 32 * count..paths];
	paths + off == n && valid_packages(ui)
}
fn valid_packages(mut ui: &[u8]) -> bool {
	if ui.first() != Some(&63) {
		return valid_ui(ui);
	}
	let mut ids = [[0u8; 20]; 8];
	let mut i = 0;
	while !ui.is_empty() {
		if i >= ids.len() || !ui.starts_with(&[63, 1]) {
			return false;
		}
		let end = 64 + 64 * word(&ui[2..]);
		if end == 64 || end > ui.len() || !valid_ui(&ui[64..end]) {
			return false;
		}
		let id = &ui[4..24];
		let name = &ui[24..40];
		if id[0] == 0
			|| ids[..i].iter().any(|a| a == id)
			|| !id
				.iter()
				.all(|v| matches!(v,0|b'a'..=b'z'|b'0'..=b'9'|b'-'|b'_'))
			|| !name.iter().any(|v| *v > 32)
			|| !name.iter().all(|v| *v == 0 || (32..127).contains(v))
			|| [id, name]
				.iter()
				.any(|v| v.windows(2).any(|p| p[0] == 0 && p[1] != 0))
		{
			return false;
		}
		ids[i].copy_from_slice(id);
		i += 1;
		ui = &ui[end..];
	}
	true
}
fn valid_ui(ui: &[u8]) -> bool {
	let mut budgets = [0usize; 256];
	for r in ui.chunks_exact(64) {
		if r[0] >= 64 {
			if !super::layout::valid(r, &mut budgets[r[0] as usize]) {
				return false;
			}
			continue;
		}
		let (x, y, w, h) = bounds(r);
		if r[0] >= 32
			|| r[1] > 11
			|| r[2] > 4
			|| !matches!(r[3],0..=12|32..=63)
			|| (r[3] >= 32 && !ui.chunks_exact(64).any(|s| s[0] == r[3] - 32 && s[1] != 0))
			|| (r[1] == 0) != (r[2] != 0)
			|| !r[12..].iter().all(|c| *c == 0 || (32..127).contains(c))
			|| (r[1] != 0
				&& (x < 24
					|| y < 120 || w == 0
					|| h == 0 || x + w > 1596
					|| y + h > 2136 || ((r[1] < 5 || r[3] != 0) && (w < 100 || h < 88))))
		{
			return false;
		}
	}
	true
}
#[cfg(not(test))]
mod device {
	use super::*;
	use core::sync::atomic::{AtomicUsize, Ordering::*};
	static mut DATA: [u8; BANK] = [0; BANK];
	static SIZE: AtomicUsize = AtomicUsize::new(0);
	unsafe extern "C" {
		fn content_read(bank: u32, dst: *mut u8, len: u32) -> i32;
	}
	pub fn load() {
		if SIZE.compare_exchange(0, 1, AcqRel, Acquire).is_err() {
			return;
		}
		// One initializer. Readers only get a slice after final publication.
		let buf = unsafe { &mut *core::ptr::addr_of_mut!(DATA) };
		let mut banks = [(0, 0, 0); 2];
		for (i, entry) in banks.iter_mut().enumerate() {
			if unsafe { content_read(i as u32, buf.as_mut_ptr(), 16) } == 0 {
				let (seq, n) = header(buf);
				*entry = (seq, n, i as u32);
			}
		}
		banks.sort_unstable();
		for (seq, n, i) in banks.into_iter().rev() {
			if seq != 0
				&& unsafe { content_read(i, buf.as_mut_ptr(), n as u32) } == 0
				&& valid(&buf[..n])
			{
				update::boot(&buf[..n], i);
				SIZE.store(n, Release);
				return;
			}
		}
		SIZE.store(0, Release);
	}
	pub fn bytes() -> &'static [u8] {
		let n = SIZE.load(Acquire);
		if n < 20 {
			return &[];
		}
		unsafe { core::slice::from_raw_parts(core::ptr::addr_of!(DATA).cast(), n) }
	}
	#[unsafe(no_mangle)]
	pub extern "C" fn rust_content_revision() -> u32 {
		update::revision()
	}
}
#[cfg(not(test))]
pub use device::*;
#[cfg(test)]
fn bytes() -> &'static [u8] {
	static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
	DATA.get_or_init(|| {
		let dir = std::env::current_dir().unwrap();
		let root = if dir.join("tools/package.py").exists() {
			dir
		} else {
			dir.parent().unwrap().to_owned()
		};
		let output = std::process::Command::new("python3")
			.current_dir(root)
			.args(["-I", "tools/package.py", "--stdout"])
			.output()
			.unwrap();
		assert!(output.status.success() && valid(&output.stdout));
		output.stdout
	})
}
pub fn count() -> usize {
	let b = bytes();
	if b.is_empty() { 2 } else { word(&b[16..]) }
}
pub fn paper(id: u8) -> &'static [u8] {
	if bytes().is_empty() || id as usize >= count() {
		return &[];
	}
	let i = 20 + id as usize * 32;
	&bytes()[i..i + 32]
}
pub fn name(id: u8) -> &'static str {
	let p = paper(id);
	if p.is_empty() {
		return "Blank";
	}
	core::str::from_utf8(&p[12..12 + p[3] as usize]).unwrap_or("Blank")
}
pub fn kind(id: u8) -> u8 {
	paper(id).first().copied().unwrap_or(0)
}
pub fn mask(id: u8) -> u8 {
	paper(id).get(2).copied().unwrap_or(15)
}
pub fn wide(id: u8) -> bool {
	paper(id).get(1).copied().unwrap_or(u8::from(id == 1)) != 0
}
pub fn spacing(id: u8) -> usize {
	word(&paper(id)[4..])
}
pub fn pattern(id: u8, mut f: impl FnMut(i32, i32, i32, i32)) {
	let b = bytes();
	let p = paper(id);
	if p.is_empty() {
		return;
	}
	let at = 20 + 32 * count() + 64 * word(&b[18..]) + long(&p[8..]) as usize;
	for a in b[at..at + 8 * word(&p[6..])].chunks_exact(8) {
		f(
			word(a) as i32,
			word(&a[2..]) as i32,
			word(&a[4..]) as i32,
			word(&a[6..]) as i32,
		)
	}
}
pub(super) fn bounds(r: &[u8]) -> (i32, i32, i32, i32) {
	(
		word(&r[4..]) as i32,
		word(&r[6..]) as i32,
		word(&r[8..]) as i32,
		word(&r[10..]) as i32,
	)
}
// All layouts share immutable paper data. Only the display thread publishes
// a selection. The preview always receives its own explicit package.
#[derive(Clone, Copy)]
pub(crate) struct Package<'a> {
	pub id: [u8; 20],
	pub name: &'a str,
	ui: &'a [u8],
}
fn layouts(b: &[u8]) -> &[u8] {
	if b.is_empty() {
		return &[];
	}
	let a = 20 + 32 * word(&b[16..]);
	&b[a..a + 64 * word(&b[18..])]
}
fn parse(mut ui: &[u8]) -> impl Iterator<Item = Package<'_>> {
	let mut legacy = ui.first() != Some(&63);
	core::iter::from_fn(move || {
		if legacy {
			legacy = false;
			return Some(Package {
				id: [0; 20],
				name: "Default",
				ui: core::mem::take(&mut ui),
			});
		}
		if ui.is_empty() {
			return None;
		}
		let end = 64 + 64 * word(&ui[2..]);
		let p = Package {
			id: ui[4..24].try_into().unwrap(),
			name: core::str::from_utf8(&ui[24..40])
				.unwrap()
				.trim_end_matches('\0'),
			ui: &ui[64..end],
		};
		ui = &ui[end..];
		Some(p)
	})
}
#[cfg(not(test))]
static ACTIVE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
std::thread_local!(static CHOICE:std::cell::Cell<usize>=const {std::cell::Cell::new(0)});
pub fn active() -> usize {
	#[cfg(test)]
	{
		CHOICE.with(|c| c.get())
	}
	#[cfg(not(test))]
	{
		ACTIVE.load(core::sync::atomic::Ordering::Acquire)
	}
}
pub fn select(id: &[u8]) {
	let index = catalog().packages().position(|p| p.id == id).unwrap_or(0);
	#[cfg(test)]
	CHOICE.with(|c| c.set(index));
	#[cfg(not(test))]
	ACTIVE.store(index, core::sync::atomic::Ordering::Release);
	super::layout::activate();
}
#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn rust_ui_package() -> u32 {
	active() as u32
}
pub fn replaces(screen: u8) -> bool {
	catalog().rows(screen).any(|r| r[1] != 0)
}
pub fn command(screen: u8, gesture: u8, x: i32, y: i32) -> Option<u8> {
	catalog()
		.rows(screen)
		.rev()
		.find(|r| {
			let (a, b, w, h) = bounds(r);
			r[3] != 0
				&& gesture == r[2]
				&& (gesture != 0 || ((a..a + w).contains(&x) && (b..b + h).contains(&y)))
		})
		.map(|r| r[3])
}
pub fn draw(screen: u8, c: &mut super::canvas::Canvas) {
	use super::{dialog, text};
	for r in catalog().rows(screen) {
		let (x, y, w, h) = bounds(r);
		let s = core::str::from_utf8(&r[12..])
			.unwrap_or("")
			.trim_end_matches('\0');
		match r[1] {
			0 => (),
			1 | 2 => text::draw_centered(
				if r[1] == 1 {
					&text::TITLE
				} else {
					&text::LABEL
				},
				c,
				x + w / 2,
				y + h / 2 + if r[1] == 1 { 26 } else { 12 },
				s,
				0,
				255,
			),
			3 | 4 => dialog::action(c, x, y + (h - 106) / 2, w, s, r[1] == 3),
			k => c.swatch(x, y, w, h, k - 4),
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn invalid_package_boundaries() {
		let b = bytes();
		let a = 20 + 32 * count();
		let mut v = b[a..a + 64 * word(&b[18..])].to_vec();
		let second = 64 + 64 * word(&v[2..]);
		assert!(valid_packages(&v));
		assert!(valid_packages(&v[64..second]));
		assert!(!valid_packages(&v[..second - 64]));
		v.copy_within(4..24, second + 4);
		assert!(!valid_packages(&v));
		v[2..4].fill(255);
		assert!(!valid_packages(&v));
	}
	#[test]
	fn package_validation() {
		let mut b = bytes().to_vec();
		assert!(valid(&b));
		assert!(!valid(&b[..50]));
		b[100] ^= 1;
		assert!(!valid(&b));
		assert_eq!(command(0, 1, 0, 0), Some(36));
		assert_eq!(command(4, 0, 260, 560), Some(7));
		assert_eq!(command(4, 2, 0, 0), Some(1));
	}
}
