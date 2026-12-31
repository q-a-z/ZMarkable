// Display-thread owner of the four spaces. Reuse Browser for every document
// and keep the origin page alive behind it. No network or pen ownership here.
use super::{
	canvas::Canvas,
	cloud,
	desk::{self, Action, Live, body, button, label},
	library::Browser,
	screens::{Info, Line, Page, outline},
	settings,
	text::{self, BODY, BOLD, LABEL, TITLE},
};
use core::fmt::Write;
mod apps;
pub(crate) mod controls;
mod dashboard;
mod dock;
mod gallery;
mod home;
mod notes;
mod packages;
mod planner;
mod store;
mod style;
use store::*;
pub const SPACES: [Page; 4] = [Page::Dashboard, Page::Home, Page::Day, Page::Apps];
const THEMES: [&str; 6] = [
	"Precision",
	"Zero UI",
	"Ghost",
	"Editorial",
	"Mechanical Cyberpunk",
	"Studio",
];
const TABS: [&str; 4] = ["Home", "Library", "Planner", "Apps"];
#[derive(Copy, Clone, PartialEq, Eq)]
enum Menu {
	Rail(Page),
	Drafts,
	Closed,
	Widgets,
	Profiles,
	WidgetSize(usize),
	Theme,
	Packages(usize),
	New,
	Bookmarks,
}
fn rule(c: &mut Canvas, x: i32, y: i32, w: i32) {
	c.fill_rect(x, y, w, 2, 255)
}
fn head(c: &mut Canvas, x: i32, y: i32, s: &str) {
	BOLD.draw(c, x, y, s, -1, 255);
}
fn clipped(c: &mut Canvas, x: i32, y: i32, w: i32, s: &str) {
	let mut end = s.len();
	while end > 0 && LABEL.width(&s[..end], 1) > w {
		end = s[..end].char_indices().last().unwrap().0
	}
	label(c, x, y, &s[..end])
}
pub fn clear(c: &mut Canvas, x: usize, y: usize, w: usize, h: usize) {
	for r in c.pixels.chunks_exact_mut(c.width).skip(y).take(h) {
		r[x..x + w].fill(0)
	}
}
pub fn fly(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, anchor: i32, up: bool) {
	super::dialog::surface(c, x, y, w, h);
	let edge = if up { y + h - 1 } else { y };
	if anchor < x {
		for r in 0..26 {
			let xx = x + 2 - r;
			clear(c, xx as usize, (287 + r) as usize, 1, (53 - 2 * r) as usize);
			c.fill_rect(xx, 287 + r, 2, 3, 255);
			c.fill_rect(xx, 337 - r, 2, 3, 255);
		}
		return;
	}
	for r in 0..26 {
		let yy = edge + if up { r } else { -r };
		clear(
			c,
			(anchor - 26 + r) as usize,
			yy as usize,
			(53 - 2 * r) as usize,
			1,
		);
		c.fill_rect(anchor - 27 + r, yy, 4, 1, 255);
		c.fill_rect(anchor + 24 - r, yy, 4, 1, 255)
	}
}
pub struct Shell {
	edit_home: Option<home::Edit>,
	preview: Option<(Live, Option<u8>)>,
	package_error: bool,
	custom: Option<u8>,
	native: bool,

	draft_mask: i32,
	notes: notes::Manager,
	pub draft_slot: u32,
	thumbnail: [u8; 252 * 308],
	draft_page: usize,
	data: [u8; SIZE],
	loaded: bool,
	failed: bool,
	full: bool,
	menu: Menu,

	pub origin: Page,
	app: usize,
	calc: apps::Calculator,
	running: Option<i64>,
	elapsed: i64,
	lap: i64,
	second: i64,
	today: u32,
	day: u32,
	offset: [usize; 3],
	editor: Option<(usize, usize)>,
	layout: usize,
	len: usize,
	entry: [u8; 74],
	tiles: [home::Tile; 8],
	wide: bool,
	return_page: Option<(u32, u32)>,
}
impl Shell {
	pub const fn new() -> Self {
		Self {
			edit_home: None,
			preview: None,
			package_error: false,
			custom: None,
			native: false,

			draft_mask: 0,
			notes: notes::Manager::new(),
			draft_slot: 0,
			thumbnail: [0; 252 * 308],
			draft_page: 0,
			data: [0; SIZE],
			loaded: false,
			failed: false,
			full: false,
			menu: Menu::Closed,

			origin: Page::Dashboard,
			app: 0,
			calc: apps::Calculator::new(),
			running: None,
			elapsed: 0,
			lap: 0,
			second: 0,
			today: 0,
			day: 0,
			offset: [0; 3],
			editor: None,
			layout: 0,
			len: 0,
			entry: [0; 74],
			tiles: [home::Tile::EMPTY; 8],
			wide: false,
			return_page: None,
		}
	}
	pub fn draft_error(&mut self) {
		self.draft_mask = -1;
		self.menu = Menu::Drafts;
	}
	pub fn remember_draft(&mut self) {
		if self.local_note() {
			return;
		}
		if self.data[10] != self.draft_slot as u8 {
			self.data[10] = self.draft_slot as u8;
			self.save();
		}
	}
	#[cfg(feature = "ui-audit")]
	pub(crate) fn audit_set(&mut self, id: u32) {
		self.app = 0;
		self.menu = Menu::Closed;
		match id {
			2 => self.menu = Menu::Rail(Page::Dashboard),
			5 | 6 => {
				self.data[12] = 1;
				self.data[7] = u8::from(id == 6);
			}
			4 => self.edit_widgets(),
			7 => self.show_notes(false),
			8 => self.show_notes(true),
			25 => self.open_packages(),
			26 => self.menu = Menu::Theme,
			11 => self.app = 1,
			12 => self.app = 2,
			_ => {}
		}
	}
	fn draft_menu(&mut self) {
		self.show_notes(false);
	}
	fn select_draft(&mut self, slot: u32, page: Page) -> Action {
		if slot >= 31 || self.draft_mask < 0 {
			return Action::Show(page);
		}
		self.draft_slot = slot;
		self.menu = Menu::Closed;
		Action::Write
	}
	fn new_draft(&mut self, page: Page) -> Action {
		self.draft_menu();
		if self.draft_mask < 0 || self.draft_mask.count_ones() >= 10 {
			return Action::Show(page);
		}
		let slot = (!(self.draft_mask as u32 | self.notes.list.saved)).trailing_zeros();
		self.select_draft(slot, page)
	}
	fn continue_draft(&mut self, page: Page) -> Action {
		self.draft_menu();
		if let Some(slot) = self.resume_slot() {
			self.select_draft(slot, page)
		} else {
			self.new_draft(page)
		}
	}
	pub fn modal(&self) -> bool {
		self.menu != Menu::Closed || self.editor.is_some()
	}
	fn package_screen(&self, page: Page, b: &Browser) -> Option<u8> {
		if self.native
			|| b.showing()
			|| b.menu_open()
			|| !self.docked(page, b)
			|| (page == Page::Apps && self.app != 0)
		{
			return None;
		}
		self.custom
			.or_else(|| SPACES.iter().position(|v| *v == page).map(|i| i as u8))
	}
	pub fn package_event(
		&mut self,
		page: Page,
		b: &Browser,
		event: super::touch::Event,
	) -> Option<Action> {
		use super::touch::Event::*;
		if self.modal() {
			return None;
		}
		let screen = self.package_screen(page, b)?;
		let (g, x, y) = match event {
			Tap(x, y) if y >= 120 => (0, x, y),
			Up => (1, 0, 0),
			Down => (2, 0, 0),
			Left => (3, 0, 0),
			Right => (4, 0, 0),
			_ => return None,
		};
		let Some(cmd) = super::content::command(screen, g, x, y) else {
			return super::content::replaces(screen).then_some(Action::None);
		};
		let mut action = Action::Show(page);
		match cmd {
			1 => {
				self.custom = None;
				self.native = SPACES
					.iter()
					.position(|v| *v == page)
					.is_some_and(|i| super::content::replaces(i as u8))
			}
			2..=5 => {
				self.custom = None;
				self.native = false;
				action = Action::Show(SPACES[cmd as usize - 2])
			}
			6 => action = Action::Show(Page::Settings),
			7 => action = self.new_draft(page),
			8 => self.draft_menu(),
			9 => action = self.continue_draft(page),
			10 => action = Action::RadioTab(1),
			11 | 12 => {
				self.app = (cmd - 10) as usize;
				self.custom = None;
				action = Action::Show(Page::Apps)
			}
			32..=63 => self.custom = Some(cmd - 32),
			_ => return None,
		}
		Some(action)
	}
	pub fn enter(&mut self, old: Page, next: Page) {
		self.edit_home = None;
		self.custom = None;
		self.native = false;
		if SPACES.contains(&old) && matches!(next, Page::Settings | Page::Wireless) {
			self.origin = old
		}
		self.menu = Menu::Closed;
		if next != Page::Day {
			self.editor = None;
		}
		if SPACES.contains(&next) && next != Page::Apps {
			self.app = 0;
		}
	}
	fn header(&self, c: &mut Canvas, page: Page, info: &Info, l: Live) {
		c.clear();
		if !SPACES.contains(&page) {
			super::marks::draw(c, super::EDGE + 39, super::EDGE + 36, 88);
			controls::arrow(c, crate::ui::EDGE + 2, 248);
			body(
				c,
				super::EDGE + 76,
				265,
				match self.origin {
					Page::Home => "Library",
					Page::Day => "Planner",
					Page::Apps => "Apps",
					_ => "Home",
				},
			);
			return;
		}
		self.gallery_header(c, page, info, l);
	}
	fn accent(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
		match self.theme() {
			1 => c.swatch(x, y, 38, 5, 4),
			2 => {
				outline(c, x, y - 6, 19, 19);
				c.swatch(x + 28, y, w - 28, 6, 5)
			}
			3 => {
				rule(c, x, y, w);
				c.swatch(x, y + 7, w, 5, 6)
			}
			4 => {
				for i in 0..w / 16 {
					c.fill_rect(x + i * 16, y, 11, 11, 255)
				}
			}
			_ => c.swatch(x, y, w, 9, if self.theme() == 5 { 4 } else { 6 }),
		}
	}
	pub fn draw(
		&mut self,
		c: &mut Canvas,
		page: Page,
		info: &Info,
		l: Live,
		b: &mut Browser,
		now: i64,
		wide: bool,
	) {
		self.load();
		self.wide = wide;
		self.preview = Some((l, info.charge_percent));
		let today = planner::day(l.utc);
		if self.day == 0 || self.day == self.today {
			self.day = today
		}
		self.today = today;
		if page == Page::Day && self.editor.is_some() {
			c.clear();
			head(c, crate::ui::EDGE, 220, "Planner");
		} else if self.docked(page, b) {
			c.clear();
			super::marks::draw(c, super::EDGE + 39, super::EDGE + 36, 88);
		} else {
			self.header(c, page, info, l);
		}
		if let Some(id) = self.package_screen(page, b)
			&& super::content::replaces(id)
		{
			super::content::draw(id, c);
		} else {
			match page {
				Page::Dashboard => self.home(c, info, l),
				Page::Home => b.shelf(c, self),
				Page::Day => self.planner(c),
				Page::Apps => self.apps(c, now),
				_ => {}
			}
		}
		let shift = (super::EDGE - 12).max(0) as usize * c.width;
		super::status::draw(
			&mut Canvas::new(&mut c.pixels[shift..], super::WIDTH, super::status::HEIGHT),
			l,
			info.charge_percent,
		);
		if self.failed {
			label(
				c,
				100,
				2130,
				"Local workspace unavailable. Changes are temporary.",
			)
		} else if self.full {
			label(c, 100, 2130, "Local workspace full")
		}
	}
	pub fn overlay(&mut self, c: &mut Canvas, b: &Browser) {
		match self.menu {
			Menu::Packages(_) => (),
			Menu::Rail(page) => self.rail(c, page),
			Menu::Profiles | Menu::WidgetSize(_) => self.widgets(c),
			Menu::Drafts => self.gallery(c),
			Menu::Widgets => self.widgets(c),
			Menu::New => {
				fly(c, 880, 363, 660, 480, 1380, false);
				for (i, s) in ["Quick note", "New folder", "Plan today", "Cancel"]
					.iter()
					.enumerate()
				{
					let y = 446 + 112 * i as i32;
					if i > 0 {
						rule(c, 926, y - 73, 568);
					}
					label(c, 934, y, s);
					if i < 3 {
						controls::chevron(c, 1460, y - 15)
					}
				}
			}
			Menu::Theme => {
				fly(c, 130, 780, 940, 859, 410, false);
				head(c, 190, 867, "Appearance");
				for (i, s) in THEMES.iter().enumerate() {
					let y = 979 + i as i32 * 105;
					body(c, 190, y, s);
					if self.theme() == i {
						self.accent(c, 190, y + 21, BODY.width(s, -1));
						crate::ui::solid::CHECK.draw(c, 969, y - 14)
					}
				}
				button(c, 166, 1527, 432, "UI packages");
			}
			Menu::Bookmarks => {
				if let Some((i, p, pages)) = b.viewed()
					&& let Some(k) = id(i).and_then(|v| self.pos(&v))
				{
					let a = &self.data[k + 72..k + 124];
					let has = (0..52).step_by(4).any(|j| num(a, j) == p + 1);
					let count = (0..52)
						.step_by(4)
						.filter(|&j| num(a, j) > 0 && num(a, j) <= pages)
						.count();
					fly(c, 710, 196, 815, 189 + 98 * count.max(1) as i32, 820, false);
					if count == 0 {
						label(c, 770, 428, "No bookmarks yet");
					}
					head(
						c,
						770,
						298,
						if has {
							"Remove bookmark"
						} else {
							"Bookmark this page"
						},
					);
					rule(c, 770, 349, 660);
					for (r, n) in (0..52)
						.step_by(4)
						.map(|j| num(a, j))
						.filter(|n| *n > 0 && *n <= pages)
						.enumerate()
					{
						let mut line = Line::new();
						let _ = write!(line, "Page {n}");
						body(c, 770, 428 + r as i32 * 98, line.as_str());
					}
				} else {
					fly(c, 710, 196, 815, 160, 820, false);
					label(c, 770, 295, "No local record")
				}
			}
			Menu::Closed => {}
		}
	}
	pub fn document(&mut self, c: &mut Canvas, b: &Browser) {
		if let Some((i, p, n)) = b.viewed() {
			if self.return_page != Some((i, p)) {
				self.remember(i, p, n);
				self.return_page = Some((i, p))
			}
			if b.reader_menu {
				crate::ui::solid::BOOKMARK.draw(c, 703, 54);
				label(c, 741, 69, "Bookmarks")
			}
		}
	}
	pub fn tap(
		&mut self,
		page: Page,
		x: i32,
		y: i32,
		b: &mut Browser,
		settings: &mut settings::Panel,
		now: i64,
	) -> Action {
		use Action::*;
		if !(0..1620).contains(&x) || !(0..2160).contains(&y) {
			return None;
		}
		match self.menu {
			Menu::Packages(index) => {
				self.package_tap(index, x, y);
				return Show(page);
			}
			Menu::Rail(_) => return self.rail_tap(page, x, y, b),
			Menu::Drafts => return self.gallery_tap(x, y, page),
			Menu::Bookmarks => {
				self.menu = Menu::Closed;
				if let Some((i, p, n)) = b.viewed()
					&& (710..1525).contains(&x)
				{
					if (196..349).contains(&y) {
						self.bookmark(i, p)
					} else if (349..1721).contains(&y)
						&& let Some(k) = id(i).and_then(|v| self.pos(&v))
					{
						let a = &self.data[k + 72..k + 124];
						if let Some(v) = (0..52)
							.step_by(4)
							.map(|j| num(a, j))
							.filter(|v| *v > 0 && *v <= n)
							.nth(((y - 349) / 98) as usize)
						{
							b.open(i, v - 1)
						}
					}
				}
				return Show(page);
			}
			Menu::Theme => {
				if (166..598).contains(&x) && (1535..1634).contains(&y) {
					self.open_packages();
					return Show(page);
				}
				if (130..1070).contains(&x) && (905..1535).contains(&y) {
					let theme = ((y - 905) / 105) as u8;
					self.data[8] = u8::from(theme != 5);
					if theme != 5 {
						self.data[4] = theme;
					}
					self.save()
				}
				self.menu = Menu::Closed;
				return Show(page);
			}
			Menu::New => {
				self.menu = Menu::Closed;
				if (880..1540).contains(&x) && (363..811).contains(&y) {
					match (y - 363) / 112 {
						0 => return self.new_draft(page),
						1 => {
							b.new_folder();
							return Show(Page::Home);
						}
						2 => {
							self.day = self.today;
							return Show(Page::Day);
						}
						_ => {}
					}
				}
				return Show(page);
			}
			Menu::Profiles | Menu::WidgetSize(_) | Menu::Widgets => {
				self.widget_touch(x, y);
				return Show(page);
			}
			Menu::Closed => {}
		}
		if b.showing() && SPACES.contains(&page) {
			if b.copying() {
				return Select(x, y);
			}
			if b.annotate(x, y) {
				return Write;
			}
			if b.bookmarks_at(x, y) {
				b.clear_export();
				self.menu = Menu::Bookmarks;
				return Show(page);
			}
			return Select(x, y);
		}
		if page == Page::Home && b.menu_open() {
			return Select(x, y);
		}
		self.return_page = core::option::Option::None;
		if self.editor.is_some() {
			self.entry_tap(x, y);
			return Show(page);
		}
		if self.docked(page, b) {
			if x < 154 && y < 96 {
				self.open_rail(page, b);
				return Show(page);
			}
			if y < 85 {
				return if (1110..1340).contains(&x) {
					RadioTab(if x < 1225 { 1 } else { 2 })
				} else {
					None
				};
			}
			return match page {
				Page::Dashboard => self.dock_home_tap(x, y, b),
				Page::Apps => {
					self.apps_touch(x, y, now);
					Show(page)
				}
				Page::Day => {
					self.planner_touch(x, y);
					Show(page)
				}
				_ => Select(x, y),
			};
		}
		if SPACES.contains(&page) && y < 350 {
			return self.header_tap(page, x, y, b);
		}
		if y < 160 {
			return if (1110..1340).contains(&x) && y < 85 {
				RadioTab(if x < 1225 { 1 } else { 2 })
			} else if x < 205 {
				Show(Page::Dashboard)
			} else {
				None
			};
		}
		if y < 330 {
			if page == Page::Settings && *settings != settings::Panel::Index {
				return Select(x, y);
			}
			return if x < 500 { Show(self.origin) } else { None };
		}
		match page {
			Page::Dashboard => self.dock_home_tap(x, y, b),
			Page::Apps => {
				self.apps_touch(x, y, now);
				Show(page)
			}
			Page::Day => {
				self.planner_touch(x, y);
				Show(page)
			}
			Page::Settings if *settings == settings::Panel::Index => {
				if Self::package_button(x, y) {
					self.open_packages();
					return Show(page);
				}
				if !(crate::ui::EDGE..crate::ui::RIGHT).contains(&x) || !(530..1982).contains(&y) {
					return None;
				}
				let idx = ((y - 530) / 242) * 2 + i32::from(x >= 810);
				match idx {
					0 | 1 => {
						if idx == 0 {
							self.menu = Menu::Theme;
						} else {
							self.edit_widgets();
						}
						Show(page)
					}
					2..=11 => Select(300, 650 + (idx - 2) * 160),
					_ => None,
				}
			}
			_ => Select(x, y),
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	fn shell() -> Shell {
		let mut s = Shell::new();
		s.load();
		s
	}
	#[test]
	fn palette_targets() {
		let mut s = shell();
		for t in 0..5 {
			s.data[4] = t;
			let mut targets = 0;
			s.cells(|key, n, x, y, w, h| {
				assert_eq!(s.tool_at(x + w / 2, y + h / 2), Some((key, n)));
				assert_eq!(s.tool_at(x, y), Some((key, n)));
				assert_eq!(s.tool_at(x + w - 1, y + h - 1), Some((key, n)));
				for (a, b) in [(x, y), (x + w - 1, y + h - 1)] {
					assert!(!Shell::tool_swap(a, b) && !Shell::tool_dismiss(a, b));
				}
				targets += 1;
			});
			assert_eq!(targets, 21);
		}
	}
	#[test]
	fn local_draft_selection() {
		let mut s = shell();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		s.draft_mask = 5;
		s.tap(Page::Dashboard, 104, 84, &mut b, &mut panel, 0);
		assert_eq!(
			s.tap(Page::Dashboard, 215, 1188, &mut b, &mut panel, 0),
			Action::Show(Page::Dashboard)
		);
		assert_eq!(
			s.tap(Page::Dashboard, 550, 630, &mut b, &mut panel, 0),
			Action::Write
		);
		assert_eq!(s.draft_slot, 2);
		s.remember_draft();
		assert_eq!(s.new_draft(Page::Dashboard), Action::Write);
		assert_eq!(s.draft_slot, 1);
		s.tap(Page::Dashboard, 104, 84, &mut b, &mut panel, 0);
		assert_eq!(
			s.tap(Page::Dashboard, 210, 1060, &mut b, &mut panel, 0),
			Action::Write
		);
		assert_eq!(s.draft_slot, 2);
		s.draft_mask = 1023;
		assert_eq!(s.new_draft(Page::Dashboard), Action::Show(Page::Dashboard));
		assert!(s.modal());
	}
	#[test]
	fn gallery_pages_do_not_alias_or_overwrite() {
		let mut s = shell();
		s.draft_mask = 1023;
		s.data[10] = 8;
		s.draft_menu();
		for i in 0..3 {
			assert_eq!(
				s.gallery_tap(1430, 930, Page::Dashboard),
				Action::Show(Page::Dashboard)
			);
			assert_eq!(s.draft_page, i + 1);
		}
		assert_eq!(s.gallery_tap(220, 637, Page::Dashboard), Action::Write);
		assert_eq!(s.draft_slot, 9);
		s.draft_mask = 7;
		s.draft_menu();
		assert_eq!(s.gallery_tap(1300, 620, Page::Dashboard), Action::Write);
		assert_eq!(s.draft_slot, 3);
		s.draft_menu();
		assert_eq!(
			s.gallery_tap(1300, 1200, Page::Dashboard),
			Action::Show(Page::Dashboard)
		);
		assert!(!s.modal());
	}
	#[test]
	fn dock_resume_week_and_recent() {
		let mut s = shell();
		let mut b = Browser::new();
		s.today = 20760;
		s.data[16] = 16;
		s.flow();
		s.tiles[0].ids = [7, 4, 8];
		for (r, id) in [7, 4, 8].into_iter().enumerate() {
			s.remember(id, 4, 9);
			assert_eq!(
				s.dock_home_tap(210, 750 + r as i32 * 86, &mut b),
				Action::Show(Page::Dashboard)
			);
			assert!(b.showing());
			assert_eq!(s.progress(id), (4, 9));
			b.view_tap(90, 60);
			assert!(!b.showing());
		}
		for j in 0..7 {
			assert_eq!(
				s.dock_home_tap(890 + j * 104, 760, &mut b),
				Action::Show(Page::Day)
			);
			assert_eq!(s.day, s.today - (s.today + 3) % 7 + j as u32);
		}
		assert_eq!(
			s.dock_home_tap(1410, 550, &mut b),
			Action::Show(Page::Dashboard)
		);
		assert!(s.docked(Page::Dashboard, &b) && s.moving_widgets());
		assert!(s.grid());
		s.toggle_grid();
		assert!(!s.grid());
		s.toggle_grid();
		assert!(s.grid());
	}
	#[test]
	fn calculator_equal_has_two_white_bars() {
		let mut s = shell();
		s.app = 1;
		let mut pixels = vec![0; 1620 * 2160];
		s.apps(&mut Canvas::new(&mut pixels, 1620, 2160), 0);
		for y in 1625..1665 {
			let i = 1620 * y + 988;
			let ink = if (1633..1639).contains(&y) || (1651..1657).contains(&y) {
				0
			} else {
				255
			};
			assert!(pixels[i..i + 48].iter().all(|v| *v == ink));
		}
	}
	#[test]
	fn planner_bottom_margin_and_today() {
		let mut s = shell();
		s.day = s.today + 1;
		for x in [240, 880] {
			for y in 2070..2160 {
				s.planner_touch(x, y);
			}
		}
		assert!(s.editor.is_none());
		s.planner_touch(1300, 1030);
		assert_eq!(s.day, s.today);
	}
	#[test]
	fn settings_walk() {
		let mut s = shell();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		for (x, y, expected) in [
			(900, 1350, settings::Panel::Power),
			(150, 1830, settings::Panel::Cloud(Default::default())),
			(900, 1850, settings::Panel::Reading),
		] {
			let Action::Select(a, c) = s.tap(Page::Settings, x, y, &mut b, &mut panel, 0) else {
				panic!()
			};
			panel.tap(a, c, Live::EMPTY);
			assert_eq!(panel, expected);
			let Action::Select(a, c) = s.tap(Page::Settings, 200, 260, &mut b, &mut panel, 0)
			else {
				panic!()
			};
			panel.tap(a, c, Live::EMPTY);
			assert_eq!(panel, settings::Panel::Index);
		}
	}
	#[test]
	fn header_destinations() {
		let mut s = shell();
		let mut b = Browser::new();
		let mut p = settings::Panel::Index;
		for (page, x, y, mode) in [
			(Page::Dashboard, 1270, 42, 2),
			(Page::Home, 1170, 42, 1),
			(Page::Day, 1270, 42, 2),
			(Page::Apps, 1170, 42, 1),
			(Page::Settings, 1270, 42, 2),
		] {
			assert_eq!(s.tap(page, x, y, &mut b, &mut p, 0), Action::RadioTab(mode));
		}
		s.app = 2;
		s.enter(Page::Apps, Page::Settings);
		assert_eq!(
			s.tap(Page::Settings, 200, 260, &mut b, &mut p, 0),
			Action::Show(Page::Apps)
		);
		s.enter(Page::Settings, Page::Apps);
		assert_eq!(s.app, 2);
		assert_eq!(
			s.tap(Page::Settings, 1260, 96, &mut b, &mut p, 0),
			Action::None
		);
	}
	#[test]
	fn studio_navigation() {
		let mut s = shell();
		let mut b = Browser::new();
		assert_eq!(s.theme(), 5);
		s.flow();
		s.today = 20760;
		assert_eq!(s.home_touch(750, 655, &mut b), Action::Show(Page::Home));
		assert_eq!(s.home_touch(950, 1055, &mut b), Action::Write);
		s.home_touch(1500, 856, &mut b);
		assert!(s.editor.is_some());
		assert!(Shell::tool_dismiss(750, 253));
		assert!(Shell::tool_dismiss(1200, 935));
		assert!(Shell::tool_swap(900, 1298));
		assert!(!Shell::tool_swap(540, 255));
	}
	#[test]
	fn arithmetic_and_timer() {
		let mut s = shell();
		for &b in b"2+3*4=" {
			s.calc.key(b)
		}
		assert_eq!(s.calc.result, Some(14.0));
		for &b in b"/0=" {
			s.calc.key(b)
		}
		assert!(s.calc.error);
		s.app = 2;
		s.apps_touch(320, 1180, 1200);
		assert!(s.tick(2500));
		assert!(!s.tick(2600));
		s.apps_touch(320, 1180, 3100);
		assert_eq!(s.elapsed, 1900);
	}
	#[test]
	fn profiles_and_marks() {
		let mut s = shell();
		s.edit_widgets();
		s.widget_touch(650, 655);
		s.widget_touch(850, 982);
		assert_eq!(s.row_layout()[0], 16);
		assert_eq!(s.data[16], 8);
		s.widget_touch(1100, 310);
		assert_eq!(s.row_layout()[0], 8);
		s.widget_touch(250, 320);
		s.widget_touch(900, 854);
		assert_eq!(s.data[5], 0);
		s.widget_touch(745, 660);
		s.widget_touch(1450, 166);
		assert_eq!(s.data[5], 1);
		assert_eq!(s.data[24], 72);
		assert_eq!(s.data[16], 8);
		for i in 0..6 {
			s.data[5] = i;
			for wide in [true, false] {
				s.wide = wide;
				s.flow();
				for (j, a) in s.tiles.iter().enumerate() {
					assert!(a.x + a.w <= crate::ui::RIGHT && a.y + a.h <= 2110);
					assert!(a.h == 0 || a.x >= crate::ui::EDGE);
					for b in &s.tiles[..j] {
						assert!(b.h == 0 || a.x != b.x || b.y + b.h <= a.y);
					}
				}
			}
		}
		s.remember(4, 8, 15);
		s.bookmark(4, 8);
		s.remember(10, 5, 12);
		s.remember(4, 11, 15);
		assert_eq!(s.progress(4), (11, 15));
		assert_eq!(num(&s.data, FIRST + 72), 9);
		assert_eq!(s.progress(10), (5, 12));
	}
	#[test]
	fn edge_navigation_keeps_reader_and_dialogs() {
		let mut s = shell();
		let mut b = Browser::new();
		assert!(s.open_rail(Page::Dashboard, &b));
		assert!(!s.open_rail(Page::Dashboard, &b));
		s.menu = Menu::Closed;
		b.open(3, 0);
		assert!(!s.open_rail(Page::Home, &b));
		assert!(b.showing());
	}
	#[test]
	fn fullscreen_targets() {
		let mut s = shell();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		s.day = 20002;
		for page in [Page::Dashboard, Page::Home, Page::Day, Page::Apps] {
			assert_eq!(
				s.tap(page, 100, 80, &mut b, &mut panel, 0),
				Action::Show(page)
			);
			assert!(s.modal());
			assert_eq!(
				s.tap(page, 880, 610, &mut b, &mut panel, 0),
				Action::Show(page)
			);
			assert!(!s.modal());
		}
		assert_eq!(
			s.tap(Page::Day, 277, 144, &mut b, &mut panel, 0),
			Action::Show(Page::Day)
		);
		assert_eq!(s.day, 20001);
		s.tap(Page::Apps, 460, 225, &mut b, &mut panel, 0);
		assert_eq!(s.app, 1);
		s.tap(Page::Apps, 302, 144, &mut b, &mut panel, 0);
		assert_eq!(s.app, 0);
		assert_eq!(
			s.tap(Page::Home, 450, 130, &mut b, &mut panel, 0),
			Action::Select(450, 130)
		);
		b.shelf_tap(450, 130, &mut s);
		assert!(!b.plain());
	}
	#[test]
	fn planner_cancel_and_save() {
		let mut s = shell();
		s.day = 20002;
		s.planner_touch(840, 900);
		s.entry_tap(146, 965);
		s.entry_tap(300, 1700);
		assert_eq!(s.rows(s.day, 1).count(), 0);
		s.planner_touch(840, 900);
		s.entry_tap(146, 965);
		s.entry_tap(930, 1700);
		assert_eq!(s.rows(s.day, 1).count(), 1);
		s.planner_touch(112, 1020);
		assert_eq!(s.data[TASKS + 5], 1);
		s.planner_touch(1420, 95);
		assert_eq!(s.rows(s.day, 1).count(), 0)
	}
	#[test]
	fn tool_previews() {
		let mut s = shell();
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		for t in 0..5 {
			s.data[4] = t;
			c.clear();
			s.tools(&mut c);
			assert!(c.pixels[..180 * 1620].iter().all(|&b| b == 0));
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/tools{t}.pgm"), out).unwrap();
			}
		}
	}
	#[test]
	fn native_screens() {
		let mut s = shell();
		let mut b = Browser::new();
		let mut panel = settings::Panel::Index;
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		let l = Live {
			utc: 1797404400,
			pen: 96,
			..Live::EMPTY
		};
		let info = Info {
			charge_percent: Some(94),
			voltage_mv: 0,
			uptime_s: 100,
			slot: "B",
			version: "host",
		};
		for (i, p) in SPACES.iter().enumerate() {
			s.tap(Page::Dashboard, 104, 84, &mut b, &mut panel, 0);
			assert!(s.modal());
			assert_eq!(
				s.tap(
					Page::Dashboard,
					100,
					548 + 128 * i as i32,
					&mut b,
					&mut panel,
					0
				),
				Action::Show(*p)
			);
		}
		for i in 0..6 {
			c.clear();
			s.data[8] = u8::from(i != 5);
			s.data[4] = i % 5;
			s.draw(&mut c, Page::Dashboard, &info, l, &mut b, 0, false);
			if !s.docked(Page::Dashboard, &b) {
				s.treatment(&mut c);
			}
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/home{i}.pgm"), out).unwrap();
			}
		}
		s.data[4] = 0;
		for (name, page, m) in [
			("home", Page::Dashboard, Menu::Closed),
			("rail", Page::Dashboard, Menu::Rail(Page::Dashboard)),
			("libdock", Page::Home, Menu::Closed),
			("gallery", Page::Dashboard, Menu::Drafts),
			("widgets", Page::Dashboard, Menu::Widgets),
			("planner", Page::Day, Menu::Closed),
			("apps", Page::Apps, Menu::Closed),
			("calc", Page::Apps, Menu::Closed),
			("themes", Page::Settings, Menu::Theme),
			("settings", Page::Settings, Menu::Closed),
			("power", Page::Settings, Menu::Closed),
			("readprefs", Page::Settings, Menu::Closed),
			("writeprefs", Page::Settings, Menu::Closed),
			("sleep", Page::Settings, Menu::Closed),
			("network", Page::Wireless, Menu::Closed),
			("stopwatch", Page::Apps, Menu::Closed),
			("asleep", Page::Dashboard, Menu::Closed),
		] {
			s.edit_home = None;
			s.menu = m;
			if m == Menu::Drafts {
				s.draft_mask = 7;
				s.data[10] = 1;
			}
			if name == "stopwatch" {
				s.app = 2;
			}
			if name == "calc" {
				s.app = 1
			}
			s.draw(&mut c, page, &info, l, &mut b, 0, false);
			if page == Page::Settings {
				match name {
					"power" => settings::Panel::Power.draw(&mut c, &info, l),
					"readprefs" => settings::Panel::Reading.draw(&mut c, &info, l),
					"writeprefs" => settings::Panel::Writing.draw(&mut c, &info, l),
					"sleep" => settings::Panel::Choose(settings::SLEEP).draw(&mut c, &info, l),
					_ => s.index(&mut c, l),
				}
			}
			if page == Page::Wireless {
				crate::ui::wireless::Picker::new().draw(&mut c, l.radio);
			}
			if !s.docked(page, &b) {
				s.treatment(&mut c);
			}
			s.overlay(&mut c, &b);
			if name == "asleep" {
				crate::ui::screens::sleep_card(&mut c);
			}
			assert!(c.pixels[1620 * 370..].iter().any(|&v| v > 0));
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
			}
		}
	}
}

#[cfg(test)]
mod studies;

impl Shell {
	pub(crate) fn modal_layout(&self) -> Option<super::layout::View> {
		use super::layout::View::*;
		Some(match self.menu {
			Menu::Packages(_) => return None,
			Menu::Rail(_) => Rail,
			Menu::Theme => Appearance,
			Menu::New => NewItem,
			Menu::Bookmarks => Bookmarks,
			Menu::Widgets => Widgets,
			Menu::Profiles => Profiles,
			Menu::WidgetSize(_) => WidgetSize,
			Menu::Drafts => match self.notes.dialog {
				Some(notes::Dialog::Menu) => NoteActions,
				Some(notes::Dialog::Rename) => Rename,
				Some(notes::Dialog::Delete) => Delete,
				None if self.notes.local => LocalNotes,
				None => Drafts,
			},
			Menu::Closed => return None,
		})
	}
	pub(crate) fn base_layout(&self, page: Page, b: &Browser) -> Option<super::layout::View> {
		use super::layout::View::*;
		if b.showing() {
			return Some(b.layout());
		}
		if self
			.package_screen(page, b)
			.is_some_and(super::content::replaces)
		{
			return None;
		}
		Some(match page {
			Page::Dashboard => Dashboard,
			Page::Home => b.layout(),
			Page::Day if self.editor.is_some() => Editor,
			Page::Day => Planner,
			Page::Apps => match self.app {
				1 => Calculator,
				2 => Stopwatch,
				_ => Apps,
			},
			_ => return None,
		})
	}
}
