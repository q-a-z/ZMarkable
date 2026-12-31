use super::*;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};
const MAX: usize = 64 * 1024;
static REV: AtomicU32 = AtomicU32::new(0);
static SLOT: AtomicU32 = AtomicU32::new(0);
static PENDING: AtomicUsize = AtomicUsize::new(0);
static READERS: AtomicUsize = AtomicUsize::new(0);
static LEN: AtomicUsize = AtomicUsize::new(0);
static mut LIVE: [u8; MAX] = [0; MAX];
static mut NEXT: [u8; BANK] = [0; BANK];
pub fn revision() -> u32 {
	REV.load(Acquire)
}
pub fn pending() -> Option<usize> {
	PENDING.load(Acquire).checked_sub(1)
}
// A reader can never retain a slice beyond the lifetime of this guard.
// Writers try once between frames. No spin or blocking in the ink loop.
pub struct Catalog(());
pub fn catalog() -> Catalog {
	let prev = READERS.fetch_add(1, AcqRel);
	assert!(prev < 0x80000000);
	Catalog(())
}
impl Drop for Catalog {
	fn drop(&mut self) {
		READERS.fetch_sub(1, Release);
	}
}
struct Writer;
impl Writer {
	fn acquire() -> Option<Self> {
		READERS
			.compare_exchange(0, 0x80000000, AcqRel, Acquire)
			.ok()
			.map(|_| Self)
	}
	fn buffers(&mut self) -> (&mut [u8; MAX], &mut [u8; BANK]) {
		unsafe {
			(
				&mut *core::ptr::addr_of_mut!(LIVE),
				&mut *core::ptr::addr_of_mut!(NEXT),
			)
		}
	}
}
impl Drop for Writer {
	fn drop(&mut self) {
		READERS.store(0, Release);
	}
}
impl Catalog {
	fn ui(&self) -> &[u8] {
		let n = LEN.load(Acquire);
		if n == 0 {
			layouts(bytes())
		} else {
			unsafe { &(&*core::ptr::addr_of!(LIVE))[..n] }
		}
	}
	pub(crate) fn packages(&self) -> impl Iterator<Item = Package<'_>> {
		parse(self.ui())
	}
	pub(crate) fn package_rows(
		&self,
		index: usize,
		screen: u8,
	) -> impl DoubleEndedIterator<Item = &[u8]> {
		let ui = if index >= 8 && pending() == Some(index - 8) {
			layouts(unsafe { &*core::ptr::addr_of!(NEXT) })
		} else {
			self.ui()
		};
		parse(ui)
			.nth(index % 8)
			.map_or(&[][..], |p| p.ui)
			.chunks_exact(64)
			.filter(move |r| r[0] == screen)
	}
	pub(crate) fn rows(&self, screen: u8) -> impl DoubleEndedIterator<Item = &[u8]> {
		self.package_rows(active(), screen)
	}
}
fn publish(live: &mut [u8], b: &[u8], slot: u32) {
	let ui = layouts(b);
	live[..ui.len()].copy_from_slice(ui);
	LEN.store(ui.len(), Release);
	SLOT.store(slot, Release);
	REV.store(long(&b[4..]), Release);
	PENDING.store(0, Release);
}
#[cfg(not(test))]
unsafe extern "C" {
	fn content_read(bank: u32, dst: *mut u8, len: u32) -> i32;
	fn content_write(bank: u32, src: *const u8, len: u32, header_only: bool) -> i32;
	fn package_receive(data: *mut *const u8) -> u32;
	fn package_result(rc: i32);
}
#[cfg(not(test))]
pub(super) fn boot(b: &[u8], slot: u32) {
	let mut lock = Writer::acquire().unwrap();
	let (live, next) = lock.buffers();
	publish(live, b, slot);
	if unsafe { content_read(1 - slot, next.as_mut_ptr(), 16) } != 0
		|| !next.starts_with(b"ZMS")
		|| next[3] >= 8
	{
		return;
	}
	let n = 16 + long(&next[8..]) as usize;
	if !(20..=BANK).contains(&n)
		|| unsafe { content_read(1 - slot, next.as_mut_ptr(), n as u32) } != 0
	{
		return;
	}
	let i = next[3] as usize;
	next[..4].copy_from_slice(b"ZMP1");
	if valid(&next[..n])
		&& revision().checked_add(1) == Some(long(&next[4..]))
		&& parse(layouts(b))
			.nth(i)
			.is_some_and(|p| parse(layouts(next)).nth(i).is_some_and(|q| q.id == p.id))
	{
		PENDING.store(i + 1, Release)
	}
}
// Merge a single validated directory entry. Paper never comes from SSH.
fn merge(
	base: &[u8],
	old: &[u8],
	entry: &[u8],
	seq: u32,
	out: &mut [u8],
) -> Result<(usize, usize), i32> {
	if old.first() != Some(&63)
		|| entry.len() < 128
		|| entry.len() % 64 != 0
		|| entry[0] != 63
		|| entry.len() != 64 + word(&entry[2..]) * 64
		|| !valid_packages(entry)
	{
		return Err(-22);
	}
	let mut pos = 0;
	let mut i = 0;
	let mut end = 0;
	for p in parse(old) {
		end = pos + 64 + p.ui.len();
		if p.id == entry[4..24] {
			break;
		}
		pos = end;
		i += 1;
	}
	if old[pos..end] == *entry {
		return Err(-114);
	}
	let size = old.len() - (end - pos) + entry.len();
	let a = 20 + 32 * word(&base[16..]);
	let tail = &base[a + layouts(base).len()..];
	let n = a + size + tail.len();
	if i >= 8 || size > MAX || n > out.len() {
		return Err(-28);
	}
	out[..a].copy_from_slice(&base[..a]);
	out[4..8].copy_from_slice(&seq.to_le_bytes());
	out[8..12].copy_from_slice(&((n - 16) as u32).to_le_bytes());
	out[18..20].copy_from_slice(&((size / 64) as u16).to_le_bytes());
	let mut k = a;
	for part in [&old[..pos], entry, &old[end..], tail] {
		out[k..k + part.len()].copy_from_slice(part);
		k += part.len();
	}
	let check = crc32(out[..12].iter().chain(&out[16..n]));
	out[12..16].copy_from_slice(&check.to_le_bytes());
	if !valid(&out[..n]) {
		return Err(-22);
	}
	Ok((n, i))
}
#[cfg(not(test))]
fn install(entry: &[u8]) -> Result<i32, i32> {
	if pending().is_some() || revision() == 0 {
		return Err(-16);
	}
	let mut lock = Writer::acquire().ok_or(-16)?;
	let (live, next) = lock.buffers();
	let (n, i) = merge(
		bytes(),
		&live[..LEN.load(Acquire)],
		entry,
		revision().checked_add(1).ok_or(-75)?,
		next,
	)?;
	let slot = 1 - SLOT.load(Acquire);
	let stage = i == active();
	if stage {
		next[..3].copy_from_slice(b"ZMS");
		next[3] = i as u8
	}
	let rc = unsafe { content_write(slot, next.as_ptr(), n as u32, false) };
	next[..4].copy_from_slice(b"ZMP1");
	if rc != 0 {
		return Err(rc);
	}
	if stage {
		PENDING.store(i + 1, Release);
		Ok(1)
	} else {
		publish(live, next, slot);
		Ok(0)
	}
}
#[cfg(not(test))]
pub fn poll() -> bool {
	let mut ptr = core::ptr::null();
	let len = unsafe { package_receive(&mut ptr) };
	if len == 0 {
		return false;
	}
	let rc =
		install(unsafe { core::slice::from_raw_parts(ptr, len as usize) }).unwrap_or_else(|e| e);
	unsafe { package_result(rc) };
	rc >= 0
}
#[cfg(test)]
pub fn poll() -> bool {
	false
}
pub fn resolve(apply: bool) -> bool {
	if pending().is_none() {
		return false;
	}
	let Some(mut lock) = Writer::acquire() else {
		return false;
	};
	let (live, next) = lock.buffers();
	let slot = 1 - SLOT.load(Acquire);
	if !apply {
		next[..4].fill(0)
	}
	#[cfg(not(test))]
	let rc = unsafe { content_write(slot, next.as_ptr(), 512, true) };
	#[cfg(test)]
	let rc = 0;
	next[..4].copy_from_slice(b"ZMP1");
	if rc != 0 {
		return false;
	}
	if apply {
		publish(live, next, slot)
	} else {
		PENDING.store(0, Release)
	}
	true
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn single_entry_and_replacement() {
		let base = bytes();
		let ui = layouts(base);
		let mut entry = ui[..64 + word(&ui[2..]) * 64].to_vec();
		let mut out = vec![0; BANK];
		assert_eq!(merge(base, ui, &entry, 9, &mut out), Err(-114));
		entry[4..24].fill(0);
		entry[4..9].copy_from_slice(b"folio");
		let (n, i) = merge(base, ui, &entry, 9, &mut out).unwrap();
		assert_eq!(i, 2);
		assert!(valid(&out[..n]));
		let more = layouts(&out[..n]).to_vec();
		assert_eq!(&more[..ui.len()], ui);
		let start = 20 + 32 * count();
		assert_eq!(&out[start + more.len()..n], &base[start + ui.len()..]);
		entry[24] = b'Z';
		let (m, k) = merge(base, &more, &entry, 10, &mut out).unwrap();
		assert_eq!((m, k), (n, i));
		assert_eq!(long(&out[4..]), 10);
		assert_eq!(layouts(&out[..m]), [ui, &entry].concat());
		out[..3].copy_from_slice(b"ZMS");
		out[3] = 2;
		assert!(!valid(&out[..m]));
		out[..4].copy_from_slice(b"ZMP1");
		assert!(valid(&out[..m]));
		entry[64] = 255;
		assert_eq!(merge(base, ui, &entry, 11, &mut out), Err(-22));
		assert_eq!(merge(base, ui, &more, 11, &mut out), Err(-22));
		assert_eq!(merge(base, ui, &entry[..64], 11, &mut out), Err(-22));
	}
}
