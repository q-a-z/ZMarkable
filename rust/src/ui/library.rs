// Display owns the current page offsets. Query the same live catalog for
// painting and hit testing, without carrying names into shell diagnostics.
use super::{
	canvas::Canvas,
	cloud,
	desk::{self, Live, body, button, hr, label},
	screens::{Info, Line, Page},
	text::{self, BODY, BOLD, LABEL},
};
use core::{
	fmt::Write,
	sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
const ROWS: usize = 5;
static OFF: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
pub fn active() -> bool {
	cloud::state()[3] != 0
}
// Keep only an iterator on the pen thread stack, even for a full catalog.
fn items(page: Page) -> impl Iterator<Item = usize> + Clone {
	let n = cloud::state()[4].clamp(0, 512) as usize;
	(0..n).filter(move |&i| {
		page != Page::Reader || (matches!(cloud::kind(i), 3..=11) && cloud::row(i).1 & 32 == 0)
	})
}
fn offset(page: Page, count: usize) -> usize {
	OFF[(page == Page::Reader) as usize]
		.load(Relaxed)
		.min(count.saturating_sub(1) / ROWS * ROWS)
}
fn index(top: usize, y: i32, count: usize) -> Option<usize> {
	if !(770..1530).contains(&y) {
		return None;
	}
	let i = top + (y - 770) as usize / 152;
	(i < count).then_some(i)
}
pub fn tap(page: Page, x: i32, y: i32) -> Option<usize> {
	let mut ids = items(page);
	let count = ids.clone().count();
	let top = offset(page, count);
	if (1548..1690).contains(&y) {
		let off = &OFF[(page == Page::Reader) as usize];
		if x < 545 {
			off.store(top.saturating_sub(ROWS), Relaxed);
		} else if x >= 1075 && top + ROWS < count {
			off.store(top + ROWS, Relaxed);
		} else if (545..1075).contains(&x) {
			return Some(0);
		}
	}
	ids.nth(index(top, y, count)?)
}
fn title(raw: &[u8]) -> &str {
	shortened(raw, 1060)
}
pub(super) fn shortened(raw: &[u8], limit: i32) -> &str {
	let n = raw.iter().position(|v| *v == 0).unwrap_or(raw.len());
	let s = core::str::from_utf8(&raw[..n])
		.unwrap_or_else(|e| core::str::from_utf8(&raw[..e.valid_up_to()]).unwrap_or(""));
	if BODY.width(s, 0) == 0 {
		return "Untitled";
	}
	let mut w = 0;
	for (i, ch) in s.char_indices() {
		if let Some(k) = BODY.font.index_of(ch) {
			w += BODY.font.advance[k] as i32;
		}
		if w > limit {
			return &s[..i];
		}
	}
	s
}
pub fn draw(c: &mut Canvas, page: Page, info: &Info, l: Live) {
	desk::dashboard(c, info, desk::date(l.utc), 412);
	let mut ids = items(page);
	let count = ids.clone().count();
	let top = offset(page, count);
	let mut heading = Line::new();
	let _ = write!(
		heading,
		"{}    {}",
		if page == Page::Reader {
			"Books"
		} else {
			"My documents"
		},
		count
	);
	BOLD.draw(c, crate::ui::EDGE, 706, heading.as_str(), 0, 255);
	button(c, 1120, 629, 410, "+ Note");
	if count == 0 {
		body(
			c,
			crate::ui::EDGE,
			948,
			if page == Page::Reader {
				"No books available"
			} else {
				"Open Sync to download your library"
			},
		);
	}
	for (j, i) in ids.by_ref().skip(top).take(ROWS).enumerate() {
		let (raw, flags) = cloud::row(i);
		if flags < 0 {
			break;
		}
		let y = 770 + j as i32 * 152;
		let (icon, kind) = match cloud::kind(i) {
			1 => (2, "FOLDER"),
			2 => (1, "NOTEBOOK"),
			3 => (0, "PDF"),
			k @ 4..=11 => (0, kind(k)),
			_ => (1, "DOCUMENT"),
		};
		desk::icon(c, icon, 145, y + 77);
		body(c, 231, y + 66, title(&raw));
		let status = if flags & 16 != 0 {
			"Local only"
		} else if flags & 4 != 0 {
			"Conflict"
		} else if flags & 8 != 0 {
			"Pending upload"
		} else if offline(flags) {
			"Not on device"
		} else if flags & 2 != 0 {
			"Partial copy"
		} else {
			"On device"
		};
		let mut line = Line::new();
		let _ = write!(
			line,
			"{}{}  /  {}",
			if flags & 1 != 0 { "Favorite  /  " } else { "" },
			status,
			kind
		);
		label(c, 232, y + 121, line.as_str());
		text::draw_right(&LABEL, c, crate::ui::RIGHT - 20, y + 90, "Open", 255);
		hr(c, y + 152);
	}
	if top > 0 {
		button(c, crate::ui::EDGE, 1565, 422, "Previous");
	}
	let mut center = Line::new();
	let _ = write!(
		center,
		"Sync   {} / {}",
		top / ROWS + 1,
		count.div_ceil(ROWS).max(1)
	);
	button(c, 580, 1565, 460, center.as_str());
	if top + ROWS < count {
		button(c, 1108, 1565, 422, "Next");
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn page_boundaries() {
		assert!(core::mem::size_of_val(&items(Page::Home)) < 128);
		assert_eq!(index(0, 770, 37), Some(0));
		assert_eq!(index(5, 1529, 37), Some(9));
		assert_eq!(index(35, 922, 37), Some(36));
		assert_eq!(index(35, 1074, 37), None);
		assert_eq!(index(0, 1548, 37), None);
		assert_eq!(title("Заметки".as_bytes()), "Заметки");
	}
}

use super::keyboard::{self, Key};
const ROOT: u32 = u32::MAX;
const PAGE: usize = 6;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
	List,
	Details,
	Search,
	Folder,
	Rename,
	Copy,
	Move,
	Trash,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
	Folder,
	All,
	Starred,
	Bin,
}
include!("document.rs");
include!("shelf.rs");
#[derive(Clone, Copy, PartialEq, Eq)]
enum InkCopy {
	Confirm,
	Info(&'static str),
}
// The previous page count stays available while a turn is in flight.
// A successful enqueue alone cannot identify the contents of the canvas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PageLoad {
	Idle,
	Requested,
	Rendering,
	Painted,
}

pub struct Browser {
	pub(crate) reader_menu: bool,
	export_msg: Option<InkCopy>,
	grid: bool,
	folder_count: usize,
	category: usize,
	tag: usize,
	everywhere: bool,
	popup: Option<(usize, u32)>,
	choices: Option<Choices>,
	pub zoom: Zoom,
	pub overlay: Overlay,
	pub resume: bool,
	origin: u32,
	preview: Option<u32>,
	bookmark: Option<u32>,
	recent: [u32; 24],
	drawer_ids: [u16; 512],
	drawer_len: usize,
	drawer_at: usize,
	selecting: bool,
	mask: [u8; 64],
	viewer: Option<(u32, u32)>,
	pub(crate) annotatable: bool,
	pages: u32,
	load: PageLoad,

	ids: [u16; 512],
	len: usize,
	top: usize,
	folder: u32,
	selected: u32,
	mode: Mode,
	filter: Filter,
	sort: usize,
	layout: usize,
	input: [u8; 96],
	used: usize,
	query: [u8; 96],
	qlen: usize,
	notice: &'static str,
}
#[cfg(not(test))]
unsafe extern "C" {
	fn cloud_batch(action: i32, dest: u32, mask: *const u8) -> i32;
	fn pdf_status() -> i32;
	fn cloud_open_page(i: u32, page: u32) -> i32;
	fn cloud_paint_page(i: u32, page: u32, dst: *mut u8) -> i32;
	fn cloud_details(i: u32, out: *mut u32);
	fn cloud_file(i: u32, action: i32, dest: u32, name: *const u8, len: u32) -> i32;
	fn cloud_edit(i: u32, action: i32) -> i32;
}
fn details(i: u32) -> [u32; 3] {
	#[cfg(not(test))]
	{
		let mut v = [ROOT, 0, 0];
		unsafe { cloud_details(i, v.as_mut_ptr()) };
		v
	}
	#[cfg(test)]
	{
		let _ = i;
		[ROOT, 0, 0]
	}
}
fn contains(raw: &[u8], q: &[u8]) -> bool {
	q.is_empty() || raw.windows(q.len()).any(|s| s.eq_ignore_ascii_case(q))
}
pub(super) fn kind(k: u32) -> &'static str {
	match k {
		1 => "Folder",
		2 => "Notebook",
		3 => "PDF",
		4 => "EPUB",
		5 => "FB2",
		6 => "FB2.ZIP",
		7 => "TXT",
		8 => "MOBI",
		9 => "HTML",
		10 => "CBZ",
		11 => "DjVu",
		_ => "Document",
	}
}
// Counts renders, not distinct documents. No identifiers leave the viewer.
static OFFLINE_NOTICES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
#[unsafe(no_mangle)]
pub extern "C" fn rust_offline_notices() -> u32 {
	OFFLINE_NOTICES.load(core::sync::atomic::Ordering::Relaxed)
}
fn offline(flags: i32) -> bool {
	flags >= 0 && flags & 64 != 0
}

fn status(flags: i32) -> &'static str {
	if flags & 32 != 0 {
		"Local trash"
	} else if flags & 4 != 0 {
		"Conflict"
	} else if flags & 8 != 0 {
		"Pending upload"
	} else if offline(flags) {
		"Not on device"
	} else if flags & 2 != 0 {
		"Partial copy"
	} else {
		"On device"
	}
}
fn action_grid(x: i32, y: i32) -> Option<usize> {
	if !(EDGE..crate::ui::RIGHT).contains(&x)
		|| !(800..1500).contains(&y)
		|| (x - EDGE) % ((INNER + 20) / 2) >= (INNER - 20) / 2
		|| (y - 800) % 140 >= 106
	{
		return None;
	}
	Some(((y - 800) / 140 * 2 + (x - EDGE) / ((INNER + 20) / 2)) as usize)
}
impl Browser {
	pub const fn new() -> Self {
		Self {
			reader_menu: false,
			export_msg: None,
			grid: false,
			folder_count: 0,
			category: 0,
			tag: 0,
			everywhere: true,
			popup: None,
			choices: None,
			zoom: Zoom::FIT,
			overlay: Overlay::None,
			resume: false,
			origin: 0,
			preview: None,
			bookmark: None,
			recent: [ROOT; 24],
			drawer_ids: [0; 512],
			drawer_len: 0,
			drawer_at: 0,
			selecting: false,
			mask: [0; 64],
			viewer: None,
			annotatable: false,
			pages: 0,
			load: PageLoad::Idle,
			ids: [0; 512],
			len: 0,
			top: 0,
			folder: ROOT,
			selected: ROOT,
			mode: Mode::List,
			filter: Filter::Folder,
			sort: 0,
			layout: 0,
			input: [0; 96],
			used: 0,
			query: [0; 96],
			qlen: 0,
			notice: "",
		}
	}
	pub fn showing(&self) -> bool {
		self.viewer.is_some()
	}
	pub(crate) fn open(&mut self, i: u32, page: u32) {
		self.zoom = Zoom::FIT;
		self.resume = false;
		self.annotatable = false;
		let changed = self.viewer.map(|v| v.0) != Some(i);
		self.reader_menu = false;
		self.export_msg = None;
		self.viewer = Some((i, page));
		self.load = PageLoad::Requested;
		if changed {
			self.bookmark = None;
			self.pages = 0;
		}
	}
	pub fn reading_tap(&mut self, x: i32, y: i32) -> Option<usize> {
		let i = tap(Page::Reader, x, y)?;
		if (770..1530).contains(&y) {
			self.open(i as u32, 0);
			None
		} else {
			Some(i)
		}
	}
	pub(crate) fn copying(&self) -> bool {
		self.export_msg.is_some()
	}
	pub(crate) fn clear_export(&mut self) {
		self.export_msg = None;
	}
	pub(crate) fn bookmarks_at(&self, x: i32, y: i32) -> bool {
		self.reader_menu && self.viewed().is_some() && (660..980).contains(&x) && y < 112
	}
	pub fn annotate(&self, x: i32, y: i32) -> bool {
		self.reader_menu && self.showing() && self.annotatable && y < 124 && x >= 1180
	}
	pub fn view_tap(&mut self, x: i32, y: i32) {
		let Some((i, p)) = self.viewer else { return };
		if let Some(state) = self.export_msg.take() {
			if state == InkCopy::Confirm && (1130..1460).contains(&x) && (408..514).contains(&y) {
				self.export_msg = Some(InkCopy::Info(cloud::export(-1, p)));
			}
			return;
		}
		if self.pages > 0 {
			if (430..1190).contains(&x) && (595..1565).contains(&y) {
				self.reader_menu = !self.reader_menu;
				return;
			}
			if !self.reader_menu {
				if super::settings::get(super::settings::TAPS) == 1
					&& self.zoom.scale == 100
					&& (180..1980).contains(&y)
				{
					if x < 270 && p > 0 {
						self.open(i, p - 1);
					} else if x >= 1350 && p + 1 < self.pages {
						self.open(i, p + 1);
					}
				}
				return;
			}
			if (124..2036).contains(&y) {
				self.reader_menu = false;
				self.export_msg = None;
				return;
			}
		}
		if self.reader_menu && self.annotatable && y < 112 && (980..1180).contains(&x) {
			self.export_msg = Some(cloud::export_block(-1).map_or(InkCopy::Confirm, InkCopy::Info));
			return;
		}
		self.export_msg = None;
		if self.zoom.scale > 100 && y < 124 && (320..660).contains(&x) {
			self.zoom = Zoom::FIT;
			return;
		}
		if y < 175 && x < 320 {
			self.viewer = None;
			return;
		}
		if y >= 1980 {
			if x < 460 && p > 0 {
				self.open(i, p - 1);
			} else if x >= 1160 && p + 1 < self.pages {
				self.open(i, p + 1);
			} else if (580..1040).contains(&x) && self.pages == 0 {
				self.open(i, p);
			}
		}
	}
	fn unavailable(&mut self, c: &mut Canvas, raw: &[u8; 96]) {
		self.pages = 0;
		self.annotatable = false;
		self.resume = false;
		self.reader_menu = false;
		self.load = PageLoad::Requested;
		self.export_msg = None;
		self.zoom = Zoom::FIT;
		super::workspace::controls::arrow(c, EDGE + 2, 55);
		label(c, EDGE + 75, 69, "Back");
		hr(c, 110);
		label(c, 100, 871, shortened(raw, 1400));
		body(c, 100, 987, "Not on device");
		label(
			c,
			100,
			1072,
			"This item is listed in Library, but its file is missing from this device.",
		);
		label(c, 100, 1140, "Only local files can be opened.");
		OFFLINE_NOTICES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
	}
	pub fn draw_view(&mut self, c: &mut Canvas) -> bool {
		let Some((i, page)) = self.viewer else {
			return false;
		};
		c.clear();

		let (raw, flags) = cloud::row(i as usize);
		if offline(flags) {
			self.unavailable(c, &raw);
			return true;
		}
		let name = title(&raw);
		let mut end = name.len();
		while end > 0 && LABEL.width(&name[..end], 1) > 315 {
			end = name[..end].char_indices().last().unwrap().0;
		}

		#[cfg(not(test))]
		let rc = unsafe {
			if self.load == PageLoad::Requested {
				let result = cloud_open_page(i, page);
				if result == 0 {
					self.load = PageLoad::Rendering;
				}
				if result == -16 {
					-11
				} else if result == 0 {
					-11
				} else {
					result
				}
			} else {
				cloud_paint_page(i, page, c.pixels.as_mut_ptr())
			}
		};
		#[cfg(test)]
		let rc = -11;
		if rc == -11 && self.pages != 0 {
			return false;
		}
		#[allow(unused_mut)]
		let mut ink_error = false;
		self.annotatable = false;
		if rc > 0 {
			self.remember(i);
			#[cfg(not(test))]
			match unsafe { pdf_status() } {
				1 => {
					self.annotatable = true;
				}
				n if n < 0 => ink_error = true,
				_ => {}
			}
			self.pages = rc as u32;
			self.load = PageLoad::Painted;
			if self.zoom.scale > 100 {
				#[cfg(not(test))]
				self.zoom.project(c.pixels, None);
			}
			expand_reader(c.pixels);
			if !self.annotatable {
				self.resume = false;
			}
			if !self.reader_menu {
				return true;
			}
		} else {
			if rc != -11 {
				self.load = PageLoad::Idle;
				self.pages = 0;
				self.resume = false;
			}
			body(
				c,
				100,
				975,
				match rc {
					-11 => "Opening page...",
					-2 => "This page is not on the device",
					-13 => "Password-protected document",
					-61 => "No readable strokes on this page",
					-12 => "Not enough memory",
					-27 => "Page exceeds the preview limit",
					-95 => "Preview unavailable for this format",
					_ => "Could not read page",
				},
			);
			if rc == -11 && self.pages == 0 {
				label(
					c,
					100,
					1060,
					"Tap the center of the page to show or hide controls.",
				);
			} else if rc == -2 {
				label(
					c,
					100,
					1060,
					"The local copy is incomplete. Go back to Library or retry.",
				);
			} else if rc == -11 && cloud::state()[5] != 0 {
				label(c, 100, 1060, "Waiting for the document worker");
			}
		}
		super::workspace::clear(c, 0, 0, 1620, 112);
		super::workspace::clear(c, 0, 2048, 1620, 112);
		super::workspace::controls::arrow(c, EDGE + 2, 55);
		label(c, EDGE + 75, 69, "Back");
		if self.zoom.scale > 100 {
			let mut v = Line::new();
			let _ = write!(v, "{}%", self.zoom.scale);
			text::draw_centered(&LABEL, c, 490, 69, v.as_str(), 0, 255);
		} else {
			label(c, 320, 69, &name[..end]);
		}
		if self.annotatable {
			text::draw_centered(&LABEL, c, 1080, 69, "Export", 0, 255);
			super::workspace::controls::pen(c, 1346, 27);
			label(c, 1416, 69, "Annotate");
		} else if ink_error {
			label(c, 1290, 69, "Ink error");
		}
		if let Some(msg) = self.export_msg {
			super::workspace::fly(c, 535, 152, 960, 388, 1080, false);
			body(c, 580, 231, "Export ink as PDF");
			label(c, 580, 297, "Copy saved marks from this page only.");
			label(c, 580, 349, "Destination: rmfakecloud via sync.");
			match msg {
				InkCopy::Info(status) => {
					label(c, 580, 474, status);
					button(c, 1230, 408, 230, "Close");
				}
				InkCopy::Confirm => {
					button(c, 570, 408, 240, "Cancel");
					super::dialog::primary(c, 1130, 408, 330, "Queue for sync");
				}
			}
		}
		hr(c, 110);
		hr(c, 2048);
		if page > 0 {
			super::solid::LEFT.draw(c, EDGE + 15, 2103);
			label(c, EDGE + 55, 2115, "Previous");
		}
		if self.pages > 0 {
			let mut line = Line::new();
			let done = ((page as u64 + 1) * 480 / self.pages as u64).min(480) as i32;
			c.fill_rect(570, 2140, 480, 2, 255);
			c.fill_rect(570, 2137, done, 8, 255);
			let _ = write!(line, "{} / {}", page + 1, self.pages);
			text::draw_centered(&LABEL, c, 810, 2116, line.as_str(), 0, 255);
		} else if rc != -11 {
			label(c, 766, 2115, "Retry");
		}
		if page + 1 < self.pages {
			label(c, crate::ui::RIGHT - 152, 2115, "Next");
			super::solid::RIGHT.draw(c, crate::ui::RIGHT - 15, 2103);
		}
		true
	}
	fn refresh(&mut self) {
		self.len = 0;
		for i in 0..cloud::state()[4].clamp(0, 512) as usize {
			let (raw, f) = cloud::row(i);
			if f < 0 || ((f & 32 != 0) != (self.filter == Filter::Bin)) {
				continue;
			}
			let [parent, _, k] = details(i as u32);
			if self.mode == Mode::Move && (k != 1 || i as u32 == self.selected) {
				continue;
			}
			if self.filter == Filter::Folder && parent != self.folder
				|| self.filter == Filter::Starred && f & 1 == 0
				|| !contains(&raw, &self.query[..self.qlen])
			{
				continue;
			}
			self.ids[self.len] = i as u16;
			self.len += 1;
		}
		let sort = self.sort;
		self.ids[..self.len].sort_unstable_by(|&a, &b| {
			let [_, sa, ka] = details(a.into());
			let [_, sb, kb] = details(b.into());
			(ka != 1)
				.cmp(&(kb != 1))
				.then_with(|| match sort {
					1 => ka.cmp(&kb),
					2 => sb.cmp(&sa),
					_ => core::cmp::Ordering::Equal,
				})
				.then_with(|| {
					let mut x = cloud::row(a.into()).0;
					let mut y = cloud::row(b.into()).0;
					x.make_ascii_lowercase();
					y.make_ascii_lowercase();
					x.cmp(&y)
				})
				.then(a.cmp(&b))
		});
		self.top = self.top.min(self.len.saturating_sub(1) / PAGE * PAGE);
	}
	fn go(&mut self, folder: u32) {
		self.category = 0;
		self.tag = 0;
		self.folder = folder;
		self.filter = Filter::Folder;
		self.top = 0;
		self.qlen = 0;
	}
	fn start(&mut self, m: Mode) {
		self.mode = m;
		self.layout = 0;
		self.used = 0;
		if m == Mode::Rename {
			let raw = cloud::row(self.selected as usize).0;
			self.used = raw.iter().position(|&b| b == 0).unwrap_or(95);
			self.input = raw;
		}
		if m == Mode::Search {
			self.used = self.qlen;
			self.input = self.query;
		}
		if m == Mode::Move {
			self.go(ROOT);
		}
	}
	fn submit(&mut self, action: i32) {
		#[cfg(not(test))]
		let rc = unsafe {
			if self.selecting {
				cloud_batch(action, self.folder, self.mask.as_ptr())
			} else if action == 1 {
				cloud_edit(self.selected, 1)
			} else {
				cloud_file(
					self.selected,
					action,
					self.folder,
					self.input.as_ptr(),
					if matches!(action, 5 | 6 | 8) {
						self.used as u32
					} else {
						0
					},
				)
			}
		};
		#[cfg(test)]
		let rc = {
			let _ = action;
			0
		};
		if rc != 0 {
			self.notice = "Cannot apply. Check name or sync status.";
			return;
		}
		self.selecting = false;
		self.mask.fill(0);
		self.mode = Mode::List;
		self.notice = "";
	}
	fn key(&mut self, k: Key) {
		match k {
			Key::Shift => self.layout = if self.layout == 1 { 0 } else { 1 },
			Key::Symbols => self.layout = if self.layout == 2 { 0 } else { 2 },
			Key::Back if self.used > 0 => {
				self.used -= 1;
				while self.used > 0 && self.input[self.used] & 192 == 128 {
					self.used -= 1;
				}
			}
			Key::Char(v) if self.used < 95 && !b"/\\\"".contains(&v) => {
				self.input[self.used] = v;
				self.used += 1;
				if self.layout == 1 {
					self.layout = 0;
				}
			}
			_ => {}
		}
	}
	pub fn tap(&mut self, x: i32, y: i32) -> Option<usize> {
		self.notice = "";
		if !(EDGE..crate::ui::RIGHT).contains(&x) {
			return None;
		}
		let busy = cloud::state()[5] != 0;
		match self.mode {
			Mode::Search | Mode::Folder | Mode::Rename | Mode::Copy => {
				if let Some(k) = keyboard::hit(self.layout, x, y) {
					self.key(k);
				}
				if (1650..1756).contains(&y) {
					if x < 780 {
						self.mode = Mode::List;
					} else if x >= 840 && self.mode == Mode::Search {
						self.query = self.input;
						self.qlen = self.used;
						self.mode = Mode::List;
						self.filter = if self.everywhere {
							Filter::All
						} else {
							Filter::Folder
						};
						self.category = 0;
						self.tag = 0;
						self.top = 0;
					} else if x >= 840 && !busy && self.used > 0 {
						self.submit(match self.mode {
							Mode::Folder => 5,
							Mode::Rename => 6,
							_ => 8,
						});
					}
				}
			}
			Mode::Trash => {
				if (930..1036).contains(&y) {
					if x < 780 {
						self.mode = Mode::List;
					} else if x >= 840 && !busy {
						self.submit(9);
					}
				}
			}
			Mode::Details => {
				let i = self.selected as usize;
				let flags = cloud::row(i).1;
				let n = action_grid(x, y)?;
				if n == 0 {
					self.mode = Mode::List;
				} else if n == 1 {
					return Some(i);
				} else if !busy && flags >= 0 {
					if flags & 32 != 0 {
						if n == 2 {
							self.submit(10);
						}
					} else if n == 7 && flags & 8 == 0 {
						self.mode = Mode::Trash;
					} else if n == 6 && cloud::kind(i) == 1 {
						self.go(self.selected);
						self.mode = Mode::List;
					} else if flags & 6 == 0 {
						match n {
							2 => self.start(Mode::Rename),
							3 => self.start(Mode::Move),
							4 if cloud::kind(i) != 1 => self.start(Mode::Copy),
							5 => self.submit(1),
							_ => {}
						}
					}
				}
			}
			Mode::List | Mode::Move => {
				let moving = self.mode == Mode::Move;
				if (350..456).contains(&y) && x >= 1220 && !moving {
					self.selecting = !self.selecting;
					self.mask.fill(0);
				} else if (350..456).contains(&y) && x < 390 && (!self.selecting || moving) {
					self.go(if self.folder == ROOT || self.filter != Filter::Folder {
						ROOT
					} else {
						details(self.folder)[0]
					});
				} else if (480..586).contains(&y) && (x - EDGE) % (INNER / 4) < INNER / 4 - 15 {
					let n = (x - EDGE) / (INNER / 4);
					if moving {
						match n {
							0 => {
								self.mode = Mode::List;
								self.go(ROOT);
								self.selecting = false;
								self.mask.fill(0);
							}
							1 => self.go(ROOT),
							3 if !busy => self.submit(7),
							_ => {}
						}
					} else if self.selecting {
						let any = self.mask.iter().any(|b| *b != 0);
						match n {
							0 => {
								for &i in &self.ids[..self.len] {
									self.mask[i as usize / 8] |= 1 << (i % 8);
								}
							}
							1 => self.mask.fill(0),
							2 if any && self.filter != Filter::Bin => {
								self.selected = ROOT;
								self.start(Mode::Move);
							}
							3 if any && !busy => {
								if self.filter == Filter::Bin {
									self.submit(10);
								} else {
									self.selected = ROOT;
									self.mode = Mode::Trash;
								}
							}
							_ => {}
						}
					} else {
						match n {
							0 => self.start(Mode::Search),
							1 => self.start(Mode::Folder),
							2 => {
								self.qlen = 0;
								self.top = 0;
								self.filter = match self.filter {
									Filter::Folder => Filter::All,
									Filter::All => Filter::Starred,
									Filter::Starred => Filter::Bin,
									Filter::Bin => Filter::Folder,
								}
							}
							_ => {
								self.sort = (self.sort + 1) % 3;
								self.top = 0;
							}
						}
					}
				} else if (650..1550).contains(&y) {
					let at = self.top + ((y - 650) / 150) as usize;
					if at < self.len {
						let i = self.ids[at] as u32;
						if self.selecting && !moving {
							self.mask[i as usize / 8] ^= 1 << (i % 8);
						} else if moving || x < 1230 && self.filter != Filter::Bin {
							if details(i)[2] == 1 {
								self.go(i);
							} else if !moving {
								self.open(i, 0);
							}
						} else if !moving {
							self.selected = i;
							self.mode = Mode::Details;
						}
					}
				} else if (1580..1686).contains(&y) {
					if x < 510 {
						self.top = self.top.saturating_sub(PAGE);
					} else if x >= 1110 && self.top + PAGE < self.len {
						self.top += PAGE;
					} else if !moving && !self.selecting && (580..1040).contains(&x) {
						return Some(0);
					}
				}
			}
		}
		None
	}
	pub fn draw(&mut self, c: &mut Canvas) {
		let [phase, err, _, _, _, busy] = cloud::state();
		let hint = if !self.notice.is_empty() {
			self.notice
		} else if busy != 0 {
			"Working..."
		} else if err != 0 {
			match err {
				-17 => "Conflict or duplicate name",
				-28 => "Storage full",
				-22 => "Invalid name or destination",
				-16 => "Item unavailable",
				-95 => "Unsupported metadata",
				_ => "Operation failed. See Sync",
			}
		} else if phase == 10 {
			"Saved locally"
		} else {
			""
		};
		match self.mode {
			Mode::Search | Mode::Folder | Mode::Rename | Mode::Copy => {
				body(
					c,
					crate::ui::EDGE,
					480,
					match self.mode {
						Mode::Folder => "New folder",
						Mode::Rename => "Rename",
						Mode::Copy => "Copy here as",
						_ => "Search",
					},
				);
				let mut raw = self.input;
				raw[self.used] = 0;
				super::dialog::field(c, crate::ui::EDGE, 565, crate::ui::INNER, 150);
				let name = title(&raw);
				let mut start = 0;
				while start < name.len() && LABEL.width(&name[start..], 1) > 1370 {
					start += name[start..].chars().next().unwrap().len_utf8();
				}
				label(
					c,
					120,
					655,
					if self.used == 0 { "_" } else { &name[start..] },
				);
				label(c, crate::ui::EDGE, 815, hint);
				keyboard::draw(c, self.layout);
				button(c, crate::ui::EDGE, 1650, 690, "Cancel");
				super::dialog::primary(
					c,
					840,
					1650,
					690,
					if self.mode == Mode::Search {
						"Find"
					} else {
						"Save"
					},
				);
			}
			Mode::Details | Mode::Trash => {
				let i = self.selected as usize;
				let (raw, flags) = cloud::row(i);
				let [parent, size, k] = details(self.selected);
				let parent_name = cloud::row(parent as usize).0;
				body(
					c,
					crate::ui::EDGE,
					460,
					if self.selecting {
						"Selected items"
					} else {
						title(&raw)
					},
				);
				let mut l = Line::new();
				let _ = write!(
					l,
					"{}   /   {} bytes   /   {}",
					kind(k),
					size,
					status(flags)
				);
				if !self.selecting {
					label(c, crate::ui::EDGE, 550, l.as_str());
					body(
						c,
						crate::ui::EDGE,
						650,
						if parent == ROOT {
							"Library"
						} else {
							title(&parent_name)
						},
					);
				}
				label(c, crate::ui::EDGE, 735, hint);
				if self.mode == Mode::Trash {
					super::dialog::surface(c, 50, 773, 1520, 325);
					label(
						c,
						90,
						846,
						"Hide on this tablet only. The server copy stays unchanged.",
					);
					button(c, 90, 930, 690, "Cancel");
					button(c, 840, 930, 690, "Move to trash");
				} else {
					let mut labels = ["Close", "Sync details", "", "", "", "", "", ""];
					if flags & 32 != 0 {
						labels[2] = "Restore";
					} else {
						if flags & 6 == 0 {
							labels[2] = "Rename";
							labels[3] = "Move";
							if k != 1 {
								labels[4] = "Duplicate";
							}
							labels[5] = if flags & 1 != 0 {
								"Unfavorite"
							} else {
								"Favorite"
							};
						}
						if k == 1 {
							labels[6] = "Open folder";
						}
						if flags & 8 == 0 {
							labels[7] = "Local trash";
						}
					}
					for (j, s) in labels.iter().enumerate() {
						if !s.is_empty() {
							button(
								c,
								EDGE + (INNER + 20) / 2 * (j as i32 % 2),
								800 + 140 * (j as i32 / 2),
								(INNER - 20) / 2,
								s,
							);
						}
					}
				}
			}
			Mode::List | Mode::Move => {
				self.refresh();
				let moving = self.mode == Mode::Move;
				button(
					c,
					90,
					350,
					300,
					if self.folder == ROOT { "Home" } else { "Up" },
				);
				if !moving {
					button(
						c,
						1220,
						350,
						310,
						if self.selecting { "Cancel" } else { "Select" },
					);
				}
				let folder = cloud::row(self.folder as usize).0;
				body(
					c,
					435,
					421,
					match self.filter {
						Filter::Folder if self.folder != ROOT => shortened(&folder, 730),
						Filter::Folder => "Library",
						Filter::All if self.qlen > 0 => "Search results",
						Filter::All => "All files",
						Filter::Starred => "Favorites",
						Filter::Bin => "Local trash",
					},
				);
				let buttons = if moving {
					["Cancel", "Root", "", "Move here"]
				} else if self.selecting {
					[
						"All",
						"Clear",
						if self.filter == Filter::Bin {
							""
						} else {
							"Move"
						},
						if self.filter == Filter::Bin {
							"Restore"
						} else {
							"Trash"
						},
					]
				} else {
					[
						"Search",
						"+ Folder",
						"Filter",
						["Name", "Type", "Size"][self.sort],
					]
				};
				for (i, s) in buttons.iter().enumerate() {
					if !s.is_empty() {
						button(c, EDGE + i as i32 * (INNER / 4), 480, INNER / 4 - 15, s);
					}
				}
				label(c, EDGE, 633, hint);
				if self.len == 0 {
					body(
						c,
						90,
						837,
						if moving {
							"Choose Move here to use this folder"
						} else {
							"No items"
						},
					);
				}
				for (j, &i) in self.ids[self.top..self.len].iter().take(PAGE).enumerate() {
					let (raw, f) = cloud::row(i.into());
					let [_, size, k] = details(i.into());
					let y = 650 + 150 * j as i32;
					super::workspace::controls::file(c, EDGE + 10, y + 28, k);
					body(c, EDGE + 134, y + 63, shortened(&raw, 1050));
					let mut l = Line::new();
					let _ = write!(
						l,
						"{}{}   /   {}   /   {} KiB",
						if f & 1 != 0 { "Starred   /   " } else { "" },
						kind(k),
						status(f),
						size.div_ceil(1024)
					);
					label(c, EDGE + 134, y + 118, l.as_str());
					text::draw_right(
						&LABEL,
						c,
						crate::ui::RIGHT - 20,
						y + 82,
						if moving {
							"Open"
						} else if self.selecting {
							if self.mask[i as usize / 8] & (1 << (i % 8)) != 0 {
								"Selected"
							} else {
								"Select"
							}
						} else {
							"Details"
						},
						255,
					);
					hr(c, y + 149);
				}
				if self.top > 0 {
					button(c, 90, 1580, 420, "Previous");
				}
				let mut l = Line::new();
				let _ = write!(
					l,
					"{}{} / {}",
					if moving { "" } else { "Sync   " },
					self.top / PAGE + 1,
					self.len.div_ceil(PAGE).max(1)
				);
				if self.selecting && !moving {
					let mut sel = Line::new();
					let _ = write!(
						sel,
						"{} selected",
						self.mask.iter().map(|b| b.count_ones()).sum::<u32>()
					);
					text::draw_centered(&BODY, c, 810, 1648, sel.as_str(), 0, 255);
				} else if !moving {
					button(c, 580, 1580, 460, l.as_str());
				}
				if self.top + PAGE < self.len {
					button(c, 1110, 1580, 420, "Next");
				}
			}
		}
	}
}
#[cfg(test)]
mod browser_tests {
	use super::*;
	#[test]
	fn input_and_navigation() {
		let mut b = Browser::new();
		b.tap(125, 539);
		assert!(b.mode == Mode::Search);
		b.key(Key::Shift);
		b.key(Key::Char(b'A'));
		b.key(Key::Char(b'b'));
		b.key(Key::Char(b'/'));
		assert_eq!(b.used, 2);
		b.tap(1150, 1700);
		assert!(b.filter == Filter::All && contains(b"abc", &b.query[..b.qlen]));
		b.tap(990, 510);
		assert!(b.filter == Filter::Starred);
		b.tap(990, 510);
		assert!(b.filter == Filter::Bin);
		b.tap(110, 410);
		assert!(b.filter == Filter::Folder);
		b.len = 7;
		b.tap(1200, 1640);
		assert_eq!(b.top, 6);
		b.tap(1200, 1640);
		assert_eq!(b.top, 6);
		b.tap(155, 1640);
		assert_eq!(b.top, 0);
		assert_eq!(b.tap(770, 1640), Some(0));
	}
	#[test]
	fn browser_renders_every_mode() {
		let mut b = Browser::new();
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		for m in [
			Mode::List,
			Mode::Details,
			Mode::Trash,
			Mode::Copy,
			Mode::Rename,
			Mode::Folder,
			Mode::Search,
			Mode::Move,
		] {
			b.start(m);
			b.draw(&mut c);
		}
		assert!(pixels.iter().any(|&v| v != 0));
	}
	#[test]
	fn file_body_opens_and_back_keeps_position() {
		let mut b = Browser::new();
		b.len = 8;
		b.top = 6;
		b.ids[6] = 35;
		assert_eq!(b.tap(200, 710), None);
		assert_eq!(b.viewer, Some((35, 0)));
		b.pages = 4;
		b.view_tap(1410, 2070);
		assert_eq!(b.viewer, Some((35, 0)));
		b.view_tap(810, 1080);
		assert!(b.reader_menu);
		b.view_tap(1410, 2070);
		assert_eq!(b.viewer, Some((35, 1)));
		assert!(!b.reader_menu);
		b.view_tap(810, 1080);
		b.view_tap(124, 92);
		assert!(!b.showing());
		assert_eq!(b.top, 6);
		b.tap(1400, 710);
		assert!(b.mode == Mode::Details && !b.showing());
	}
	#[test]
	fn selection_across_pages() {
		let mut b = Browser::new();
		b.len = 8;
		b.ids[0] = 23;
		b.ids[6] = 37;
		b.tap(1400, 402);
		assert!(b.selecting);
		b.tap(800, 700);
		b.tap(1200, 1640);
		b.tap(700, 710);
		assert_eq!(b.mask[2], 128);
		assert_eq!(b.mask[4], 32);
		b.tap(550, 530);
		assert_eq!(b.mask, [0; 64]);
		b.tap(1400, 402);
		assert!(!b.selecting);
	}
	#[test]
	fn distinct_hit_targets() {
		for j in 0..8 {
			assert_eq!(
				action_grid(445 + 730 * (j % 2), 853 + 140 * (j / 2)),
				Some(j as usize)
			);
		}
		assert_eq!(action_grid(806, 837), None);
		assert_eq!(action_grid(500, 923), None);
	}
}

impl Browser {
	pub fn search(&mut self) {
		self.selecting = false;
		self.mask.fill(0);
		self.start(Mode::Search)
	}
	pub fn new_folder(&mut self) {
		self.selecting = false;
		self.mask.fill(0);
		self.start(Mode::Folder)
	}
	// Overlays and zoom do not change the underlying page.
	pub fn rendered_page(&self) -> Option<(u32, u32)> {
		self.viewer
			.filter(|_| self.load == PageLoad::Painted && self.pages != 0)
	}
	pub fn viewed(&self) -> Option<(u32, u32, u32)> {
		if self.overlay != Overlay::None {
			return None;
		}
		self.rendered_page().map(|(i, p)| (i, p, self.pages))
	}
}

// Source and saved annotations share the 1440 x 1800 viewport. Enlarge
// the composited view only, in place, moving outward from the centre.
fn expand_reader(buf: &mut [u8]) {
	for y in (0..1017).chain((1017..2025).rev()) {
		let from = (180 + y * 8 / 9) * 1620 + 90;
		let dst = (67 + y) * 1620;
		for x in (0..810).chain((810..1620).rev()) {
			buf[dst + x] = buf[from + x * 8 / 9];
		}
	}
	buf[..67 * 1620].fill(0);
	buf[2092 * 1620..].fill(0);
}
#[test]
fn queued_turn_is_not_a_painted_page() {
	let mut b = Browser::new();
	b.open(7, 0);
	b.pages = 32;
	b.load = PageLoad::Painted;
	assert_eq!(b.viewed(), Some((7, 0, 32)));
	b.open(7, 1);
	assert_eq!(b.viewed(), None);
	b.load = PageLoad::Rendering;
	assert_eq!(b.rendered_page(), None);
	assert_eq!(b.viewed(), None);
	b.load = PageLoad::Painted;
	assert_eq!(b.viewed(), Some((7, 1, 32)));
}
#[test]
fn reader_commands_require_visible_menu() {
	let mut b = Browser::new();
	b.open(0, 0);
	b.load = PageLoad::Painted;
	b.pages = 3;
	b.annotatable = true;
	b.view_tap(90, 60);
	assert!(b.showing() && !b.annotate(1290, 60));
	b.view_tap(810, 1080);
	assert!(b.annotate(1290, 60));
	b.view_tap(810, 1080);
	assert!(!b.reader_menu);
	b.reader_gesture(Gesture::Transform {
		from: (810, 1080),
		to: (810, 1080),
		ratio: 150,
	});
	assert_eq!(b.zoom.scale, 150);
	assert_eq!((b.zoom.x, b.zoom.y), (240, 300));
	b.view_tap(810, 1080);
	assert!(b.bookmarks_at(810, 50));
	assert!(!b.bookmarks_at(1050, 50));
	b.view_tap(1080, 50);
	assert!(b.menu_open());
	b.view_tap(1310, 460);
	assert!(!b.menu_open());
	b.export_msg = Some(InkCopy::Confirm);
	b.view_tap(1080, 50);
	assert!(!b.menu_open());
	b.export_msg = Some(InkCopy::Confirm);
	b.view_tap(1310, 460);
	assert!(matches!(b.export_msg, Some(InkCopy::Info(_))));
	b.view_tap(810, 1080);
	assert!(b.reader_menu && !b.menu_open());
	assert!(LABEL.width("Bookmarks", 1) < 238);
	for line in [
		"Copy saved marks from this page only.",
		"Destination: rmfakecloud via sync.",
	] {
		assert!(LABEL.width(line, 1) < 875);
	}
	for msg in [
		"Read only. Uploads are disabled.",
		"Enable exports in Cloud & Sync.",
		"Preparing copy. Check Cloud & Sync",
	] {
		assert!(LABEL.width(msg, 1) < 650, "{msg}");
	}
	b.view_tap(490, 50);
	assert_eq!(b.zoom, Zoom::FIT);
}
#[test]
fn full_page_matches_immutable_source() {
	let mut p: Vec<u8> = (0usize..1620 * 2160)
		.map(|k| ((k * 131 + k / 1620) % 251) as u8)
		.collect();
	let source = p.clone();
	expand_reader(&mut p);
	for y in 0..2160 {
		for x in 0..1620 {
			let expected = if (67..2092).contains(&y) {
				source[(180 + (y - 67) * 8 / 9) * 1620 + 90 + x * 8 / 9]
			} else {
				0
			};
			assert_eq!(p[y * 1620 + x], expected, "{x},{y}");
		}
	}
}

impl Browser {
	pub(crate) fn layout(&self) -> super::layout::View {
		use super::layout::View::*;
		if self.export_msg.is_some() {
			return Export;
		}
		if self.showing() {
			return if self.pages == 0 {
				Loading
			} else if self.reader_menu {
				Reader
			} else {
				Reading
			};
		}
		if self.choices.is_some() {
			return FileChoices;
		}
		if self.popup.is_some() {
			return FileMenu;
		}
		match self.mode {
			Mode::List if self.selecting => Selection,
			Mode::List if self.grid => LibraryGrid,
			Mode::List => LibraryList,
			Mode::Details => Details,
			Mode::Search => Search,
			Mode::Folder => Folder,
			Mode::Rename => RenameFile,
			Mode::Copy => Copy,
			Mode::Move => Move,
			Mode::Trash => Trash,
		}
	}
}

#[cfg(test)]
#[test]
fn unavailable_copy_keeps_back_and_never_annotates() {
	assert!(!offline(-1) && !offline(2) && offline(66));
	assert_eq!(status(66), "Not on device");
	assert_eq!(status(2), "Partial copy");
	assert_eq!(status(66 | 4), "Conflict");
	let mut b = Browser::new();
	b.open(1, 0);
	b.pages = 4;
	b.annotatable = true;
	b.reader_menu = true;
	let mut pixels = vec![0; 1620 * 2160];
	let mut c = Canvas::new(&mut pixels, 1620, 2160);
	b.unavailable(&mut c, &[b'x'; 96]);
	assert!(b.load == PageLoad::Requested && b.pages == 0 && !b.annotatable && !b.reader_menu);
	assert!(c.pixels[930 * 1620..1000 * 1620].contains(&255));
	b.view_tap(82, 52);
	assert!(!b.showing());
}
