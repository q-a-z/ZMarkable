//! A layout is a projection of a live view. All source pixels are captured
//! before painting any destination so swaps and cycles need no draw ordering.
use super::{
	canvas::Canvas,
	content::{bounds as raw_bounds, catalog},
	dialog, text,
	touch::Event,
	workspace::controls,
};
use core::sync::atomic::{AtomicU32, Ordering};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum View {
	Reader = 64,
	Reading = 65,
	Export = 66,
	Bookmarks = 67,
	Drawer = 68,
	Browse = 69,
	Confirm = 70,
	Note = 71,
	Local = 72,
	Annotate = 73,
	Toolbar = 74,
	Tools = 75,
	Templates = 76,
	Settings = 77,
	Display = 78,
	Writing = 79,
	Clock = 80,
	Power = 81,
	Access = 82,
	Device = 83,
	Pens = 84,
	Alternate = 85,
	Preferences = 86,
	ReadingPrefs = 87,
	Quick = 88,
	Wifi = 89,
	Bluetooth = 90,
	Password = 91,
	Profile = 92,
	Forget = 93,
	Drafts = 94,
	LocalNotes = 95,
	NoteActions = 96,
	Rename = 97,
	Delete = 98,
	Rail = 99,
	Widgets = 100,
	Profiles = 101,
	WidgetSize = 102,
	Appearance = 103,
	NewItem = 104,
	LibraryList = 105,
	LibraryGrid = 106,
	FileMenu = 107,
	FileChoices = 108,
	Details = 109,
	Search = 110,
	Folder = 111,
	RenameFile = 112,
	Copy = 113,
	Move = 114,
	Trash = 115,
	Selection = 116,
	Dashboard = 117,
	Planner = 118,
	Apps = 119,
	Calculator = 120,
	Stopwatch = 121,
	Editor = 122,
	Sleep = 123,
	Cloud = 124,
	Servers = 125,
	Schedule = 126,
	Transfer = 127,
	SyncPower = 128,
	Storage = 129,
	Conflicts = 130,
	History = 131,
	Files = 132,
	AddServer = 133,
	CloudOption = 134,
	Link = 135,
	SyncDocument = 136,
	CloudConfirm = 137,
	Status = 138,
	RetryNote = 139,
	RetryPdf = 140,
	Loading = 141,
}
type Rect = (i32, i32, i32, i32);
fn contains((a, b, w, h): Rect, x: i32, y: i32) -> bool {
	(a..a + w).contains(&x) && (b..b + h).contains(&y)
}
// Pre-existing packages encode the old Settings cells as absolute pixels.
// Resolve complete cells before validation, drawing, preview and inverse taps.
// Free-form rectangles outside those slots retain their authored coordinates.
fn slot(view: u8, rect: Rect) -> Rect {
	let (x, y, w, h) = rect;
	if view == View::Settings as u8
		&& matches!(x, 90 | 830)
		&& w == 694
		&& h == 242
		&& (530..=1740).contains(&y)
		&& (y - 530) % 242 == 0
	{
		let col = i32::from(x == 830);
		return (
			super::EDGE + col * (super::INNER + 40) / 2,
			y,
			(super::INNER - 40) / 2,
			h,
		);
	}
	rect
}
fn bounds(r: &[u8]) -> Rect {
	let rect = raw_bounds(r);
	if (r[0] == View::Settings as u8 || r[0] == View::Writing as u8)
		&& matches!(r[1], 5..=11)
		&& matches!(
			rect,
			(90, 480, 206, 6) | (90, 481, 244, 6) | (90, 488, 194, 5)
		) {
		return (super::EDGE, rect.1, rect.2, rect.3);
	}
	slot(r[0], rect)
}
fn source(r: &[u8]) -> Rect {
	slot(r[0], raw_bounds(&r[8..]))
}
#[test]
fn legacy_settings_cells_follow_page_edges() {
	for row in 0..6 {
		let y = 530 + 242 * row;
		assert_eq!(slot(77, (90, y, 694, 242)), (24, y, 766, 242));
		assert_eq!(slot(77, (830, y, 694, 242)), (830, y, 766, 242));
		assert_eq!(slot(70, (90, y, 694, 242)), (90, y, 694, 242));
	}
}
fn fits(id: u8, (x, y, w, h): Rect) -> bool {
	if w <= 0 || h <= 0 || x + w > 1620 || y + h > 2160 {
		return false;
	}
	match id {
		74 => x + w <= 856 && y + h <= 112,
		71..=73 | 139 | 140 => y >= 60 && y + h <= 170,
		138 => y + h <= 60,
		88 => x >= 854 && x + w <= 1530 && y >= 145 && y + h <= 1007,
		_ => true,
	}
}
pub(super) fn valid(r: &[u8], cost: &mut usize) -> bool {
	let (id, style) = (r[0], r[1]);
	let dst @ (x, y, w, h) = bounds(r);
	let src = source(r);
	if id > View::Loading as u8 {
		return false;
	}
	if style == 253 {
		if id == View::Templates as u8 {
			return fits(id, dst) && y >= 184 && w >= 1110 && h >= 1210;
		}
		return id == 74 && x <= 764 && (184..=2048).contains(&y);
	}
	if style == 254 {
		return (1..=4).contains(&r[2]) && (1..=4).contains(&r[3]);
	}
	if !fits(id, dst) || (src.2 != 0 && !fits(id, src)) {
		return false;
	}
	if style == 17 {
		let extra = r[2] as i32 - 1;
		if !fits(id, (x, y, w + extra, h + extra))
			|| src != (0, 0, 0, 0)
			|| !(1..=8).contains(&r[2])
			|| r[3] > 3
		{
			return false;
		}
		*cost += w.max(h) as usize * (r[2] as usize).pow(2);
	}
	*cost += (w * h) as usize + (src.2 * src.3) as usize;
	if *cost > 1620 * 2160 * 4
		|| style > 17
		|| !r[20..].iter().all(|v| *v == 0 || (32..127).contains(v))
	{
		return false;
	}
	if src == (0, 0, 0, 0) {
		if style == 0 {
			return false;
		}
	} else if !fits(id, src) || id == 123 {
		return false;
	}
	match style {
		3 | 4 => w >= 96 && h >= 88,
		13 | 15 => w >= 40 && h >= 40,
		_ => true,
	}
}
static ORIGIN: AtomicU32 = AtomicU32::new(382 | (1872 << 16));
pub fn activate() {
	let (x, y) = View::Toolbar.position();
	ORIGIN.store(x as u32 | (y as u32) << 16, Ordering::Relaxed);
}
#[inline]
pub fn bar() -> (i32, i32) {
	let p = ORIGIN.load(Ordering::Relaxed);
	((p & 65535) as i32, (p >> 16) as i32)
}
impl View {
	pub fn gallery() -> Rect {
		catalog()
			.rows(Self::Templates as u8)
			.find(|r| r[1] == 253)
			.map(bounds)
			.unwrap_or((240, 210, 1140, 1302))
	}
	fn position(self) -> (i32, i32) {
		catalog()
			.rows(self as u8)
			.find(|r| r[1] == 253)
			.map(|r| {
				let (x, y, _, _) = bounds(r);
				(x, y)
			})
			.unwrap_or((382, 1872))
	}
	pub fn event(self, e: Event) -> Option<Event> {
		let g = match e {
			Event::Tap(x, y) => return self.point(x, y).map(|(x, y)| Event::Tap(x, y)),
			Event::Up => 1,
			Event::Down => 2,
			Event::Left => 3,
			Event::Right => 4,
			_ => return Some(e),
		};
		let mapped = catalog()
			.rows(self as u8)
			.find(|r| r[1] == 254 && r[2] == g)
			.map_or(g, |r| r[3]);
		Some([Event::Up, Event::Down, Event::Left, Event::Right][mapped as usize - 1])
	}
	// A drag keeps its initial control, even when crossing its new boundary.
	pub fn drag(self, x: i32, y: i32, end: i32) -> Option<(i32, i32, i32)> {
		let (u, v) = self.point(x, y)?;
		for r in catalog().rows(self as u8).rev().filter(|r| r[1] < 253) {
			let dst @ (left, _, w, _) = bounds(r);
			let (a, _, width, _) = source(r);
			if width > 0 && contains(dst, x, y) {
				return Some((u, v, a + (end - left).clamp(0, w - 1) * width / w));
			}
		}
		Some((u, v, end))
	}
	pub fn point(self, x: i32, y: i32) -> Option<(i32, i32)> {
		let mut erased = false;
		for r in catalog().rows(self as u8).rev().filter(|r| r[1] < 253) {
			let src @ (u, v, sw, sh) = source(r);
			let dst @ (a, b, w, h) = bounds(r);
			if contains(dst, x, y) {
				if sw > 0 {
					return Some((u + (x - a) * sw / w, v + (y - b) * sh / h));
				}
				// Decorations have no command. A paper fill suppresses hidden controls.
				if r[1] == 12 || r[1] == 15 {
					return None;
				}
			}
			erased |= contains(src, x, y);
		}
		(!erased).then_some((x, y))
	}
	pub fn draw(self, c: &mut Canvas, scratch: &mut [u8]) {
		self.offset(c, scratch, 0, 0)
	}
	pub fn offset(self, c: &mut Canvas, scratch: &mut [u8], ox: i32, oy: i32) {
		self.project(c, scratch, ox, oy, super::content::active());
	}
	pub(crate) fn project(
		self,
		c: &mut Canvas,
		scratch: &mut [u8],
		ox: i32,
		oy: i32,
		index: usize,
	) {
		let data = catalog();
		let blocks = || data.package_rows(index, self as u8).filter(|r| r[1] < 253);
		let stride = c.width;
		for r in blocks() {
			let (x, y, w, h) = source(r);
			if w == 0 || r[1] != 0 {
				continue;
			}
			for j in 0..h {
				let a = (y + oy + j) as usize * stride + (x + ox) as usize;
				scratch[a..a + w as usize].copy_from_slice(&c.pixels[a..a + w as usize]);
			}
		}
		for r in blocks() {
			let (x, y, w, h) = source(r);
			if w != 0 {
				super::workspace::clear(
					c,
					(x + ox) as usize,
					(y + oy) as usize,
					w as usize,
					h as usize,
				)
			}
		}
		for r in blocks() {
			let (a, b, w, h) = bounds(r);
			let (x, y) = (a + ox, b + oy);
			let s = core::str::from_utf8(&r[20..])
				.unwrap_or("")
				.trim_end_matches('\0');
			match r[1] {
				0 => {
					let (u, v, sw, sh) = source(r);
					for j in 0..h {
						let start = (y + j) as usize * stride + x as usize;
						let addr = (v + oy + j * sh / h) as usize * stride + (u + ox) as usize;
						let out = &mut c.pixels[start..start + w as usize];
						if w == sw {
							out.copy_from_slice(&scratch[addr..addr + w as usize])
						} else {
							for (k, d) in out.iter_mut().enumerate() {
								*d = scratch[addr + k * sw as usize / w as usize]
							}
						}
					}
				}
				1 | 2 | 16 => {
					let (font, shift) = match r[1] {
						1 => (&text::TITLE, 26),
						16 => (&text::BODY, 18),
						_ => (&text::LABEL, 12),
					};
					text::draw_centered(font, c, x + w / 2, y + h / 2 + shift, s, -1, 255);
				}
				3 | 4 => dialog::action(c, x, y + (h - 106) / 2, w, s, r[1] == 3),
				5..=11 => c.swatch(x, y, w, h, r[1] - 4),
				12 => super::workspace::clear(c, x as usize, y as usize, w as usize, h as usize),
				13 => controls::frame(c, x, y, w, h, 16),
				14 => {
					for j in y..y + h {
						let first = j as usize * stride + x as usize;
						for v in &mut c.pixels[first..first + w as usize] {
							*v = if *v == 0 { 255 } else { 0 }
						}
					}
				}
				15 => dialog::surface(c, x, y, w, h),
				17 => {
					let u = if r[3] & 1 != 0 { w - 1 } else { 0 };
					let v = if r[3] & 2 != 0 { h - 1 } else { 0 };
					controls::path(c, x, y, &[(u, v), (w - 1 - u, h - 1 - v)], r[2] as i32);
				}
				_ => (),
			}
		}
	}
}
impl super::settings::Panel {
	pub fn layout(&self) -> View {
		use super::settings::Panel::*;
		match self {
			Index => View::Settings,
			Display => View::Display,
			Writing => View::Writing,
			Clock => View::Clock,
			Power => View::Power,
			EditAccess(_)|Access => View::Access,
			Device => View::Device,
			Tools => View::Pens,
			Alternate => View::Alternate,
			Reading => View::ReadingPrefs,
			Choose(_) => View::Preferences,
			Cloud(f) => f.layout(),
		}
	}
}
impl super::library::Overlay {
	pub fn layout(self) -> Option<View> {
		use super::library::Overlay::*;
		Some(match self {
			None => return Option::None,
			Drawer => View::Drawer,
			Browse => View::Browse,
			Confirm => View::Confirm,
			Tools => View::Tools,
		})
	}
}
