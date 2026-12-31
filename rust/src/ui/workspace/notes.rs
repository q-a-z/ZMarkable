use super::super::keyboard::{self, Key};
use super::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Row {
	bytes: u32,
	saved: u8,
	pub(super) pin: u8,
	name: [u8; 46],
}
const EMPTY: Row = Row {
	bytes: 0,
	saved: 0,
	pin: 0,
	name: [0; 46],
};
#[repr(C)]
pub(super) struct Catalog {
	revision: u32,
	drafts: u32,
	pub(super) saved: u32,
	pub(super) rows: [Row; 31],
}
const _: () = assert!(core::mem::size_of::<Catalog>() == 1624);
#[cfg(not(test))]
unsafe extern "C" {
	fn notes_catalog(out: *mut Catalog) -> i32;
	fn notes_action(id: u32, revision: u32, op: u32, name: *const u8, len: u32) -> i32;
	fn notes_preview(slot: u32, dst: *mut u8) -> i32;
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialog {
	Menu,
	Rename,
	Delete,
}
pub(super) struct Manager {
	pub(super) list: Catalog,
	pub(super) local: bool,
	pub(super) message: Option<&'static str>,
	pub(super) dialog: Option<Dialog>,
	id: u32,
	anchor: i32,
	valid: bool,
	name: [u8; 45],
	len: usize,
	layout: usize,
}
impl Manager {
	pub(super) const fn new() -> Self {
		Self {
			list: Catalog {
				revision: 0,
				drafts: 0,
				saved: 0,
				rows: [EMPTY; 31],
			},
			local: false,
			message: None,
			dialog: None,
			anchor: 0,
			id: 0,
			valid: false,
			name: [0; 45],
			len: 0,
			layout: 0,
		}
	}
}
const WIDTH: i32 = 470;
const TOP: i32 = 919;
const FIRST: i32 = TOP + 116;
const ROW: i32 = 88;
impl Manager {
	fn left(&self) -> i32 {
		(self.anchor - WIDTH / 2).clamp(54, 1566 - WIDTH)
	}
	fn rows(&self) -> i32 {
		if self.local { 5 } else { 6 }
	}
}
impl Shell {
	pub(super) fn note_actions(&self, c: &mut Canvas) {
		let n = &self.notes;
		let x = n.left();
		let row = n.list.rows[n.id as usize];
		fly(
			c,
			x,
			TOP,
			WIDTH,
			FIRST - TOP + ROW * n.rows() + 12,
			n.anchor,
			false,
		);
		clipped(
			c,
			x + 30,
			TOP + 49,
			WIDTH - 60,
			self.note_name(n.id).as_str(),
		);
		let mut info = Line::new();
		let _ = write!(
			info,
			"{}  /  {} KB",
			if n.local { "Local note" } else { "Saved draft" },
			row.bytes.div_ceil(1024)
		);
		label(c, x + 30, TOP + 94, info.as_str());
		c.fill_rect(x + 25, FIRST, WIDTH - 50, 2, 255);
		for i in 0..n.rows() {
			let y = FIRST + i * ROW;
			use crate::ui::solid;
			let (title, icon) = match i {
				0 => ("Open", solid::OPEN),
				1 => ("Rename", solid::RENAME),
				2 => (if row.pin == 0 { "Pin" } else { "Unpin" }, solid::PIN),
				3 => ("Duplicate", solid::COPY),
				4 if n.local => ("Queue for sync", solid::UPLOAD),
				4 => ("Save to Library", solid::SAVE),
				_ => ("Delete…", solid::TRASH),
			};
			if i == 5 {
				c.fill_rect(x + 25, y, WIDTH - 50, 1, 255);
			}
			icon.draw(c, x + 50, y + 44);
			label(c, x + 95, y + 56, title);
		}
	}

	pub(super) fn reload_notes(&mut self) {
		#[cfg(not(test))]
		{
			let rc = unsafe { notes_catalog(&mut self.notes.list) };
			self.draft_mask = if rc < 0 {
				rc
			} else if self.notes.local {
				self.notes.list.saved as i32
			} else {
				self.notes.list.drafts as i32
			};
		}
		self.draft_page = self
			.draft_page
			.min((self.draft_mask.max(0).count_ones() as usize).saturating_sub(1) / 3);
	}
	pub(super) fn show_notes(&mut self, local: bool) {
		self.notes.local = local;
		self.notes.dialog = None;
		self.notes.message = None;
		self.draft_page = 0;
		self.menu = Menu::Drafts;
		self.reload_notes();
	}
	pub fn local_note(&self) -> bool {
		self.notes.list.saved & (1 << self.draft_slot) != 0
	}
	pub(super) fn note_name(&self, id: u32) -> Line {
		let mut line = Line::new();
		let data = &self.notes.list.rows[id as usize].name;
		let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
		if end > 0 {
			let _ = line.write_str(core::str::from_utf8(&data[..end]).unwrap_or("?"));
		} else {
			let _ = write!(line, "Note {:02}", id + 1);
		}
		line
	}
	pub(super) fn preview_note(&mut self, id: u32) -> bool {
		#[cfg(not(test))]
		{
			unsafe { notes_preview(id, self.thumbnail.as_mut_ptr()) == 0 }
		}
		#[cfg(test)]
		{
			let _ = id;
			true
		}
	}
	pub(super) fn open_note_menu(&mut self, id: u32, anchor: i32) {
		self.notes.anchor = anchor;
		self.notes.id = id;
		self.notes.dialog = Some(Dialog::Menu);
		self.notes.valid = false;
		self.notes.message = None;
	}
	// The pen worker only calls this after its final snapshot has been verified.
	pub fn save_to_library(&mut self) {
		let id = self.draft_slot;
		self.draft_menu();
		if self.draft_mask < 0 {
			return;
		}
		if self.draft_mask & (1 << id) == 0 {
			self.notes.message = Some("Write on the sheet before saving.");
			return;
		}
		self.notes.id = id;
		self.manage_note(4);
	}
	pub fn return_to_local(&mut self) {
		let id = self.draft_slot;
		self.show_notes(true);
		self.reveal_note(id);
	}
	fn reveal_note(&mut self, id: u32) {
		if let Some(n) = (0..31).find(|&n| self.ordered(n) == Some(id)) {
			self.draft_page = n / 3;
		}
	}
	fn manage_note(&mut self, op: u32) {
		let id = self.notes.id;
		if self.draft_mask < 0 || id >= 31 || self.draft_mask & (1 << id) == 0 {
			return;
		}
		let value = core::str::from_utf8(&self.notes.name[..self.notes.len])
			.unwrap_or("")
			.trim();
		if op == 1 && value.is_empty() {
			self.notes.message = Some("Enter a name.");
			return;
		}
		#[cfg(not(test))]
		let rc = unsafe {
			notes_action(
				id,
				self.notes.list.revision,
				op,
				value.as_ptr(),
				value.len() as u32,
			)
		};
		#[cfg(test)]
		let rc = 0i32;
		self.notes.dialog = None;
		if rc < 0 {
			self.reload_notes();
			self.notes.message = Some(match rc {
				-28 => "No space or no free slots. Nothing changed.",
				-116 => "Notes changed. Open the menu again.",
				_ => "Could not verify the change. Check the list.",
			});
			return;
		}
		if (op == 5 || op == 4) && self.data[10] == id as u8 {
			self.data[10] = 255;
			self.save();
		}
		if op == 4 {
			self.show_notes(true);
		} else if op == 3 {
			self.draft_menu();
		} else {
			self.reload_notes();
		}
		if op != 5 {
			self.reveal_note(if op == 3 { rc as u32 } else { id });
		}
		self.notes.message = Some(match op {
			1 => "Renamed",
			2 => "Pin updated",
			3 => "Copy created in Drafts",
			4 => "Saved to Library / Local notes",
			_ => "Draft deleted",
		});
	}
	pub(super) fn note_dialog(&mut self, c: &mut Canvas) {
		let id = self.notes.id;
		let row = self.notes.list.rows[id as usize];
		let name = self.note_name(id);
		let mode = self.notes.dialog.unwrap();
		if mode == Dialog::Rename {
			super::super::dialog::surface(c, 55, 362, 1510, 1350);
			head(c, 115, 480, "Rename");
			let s = core::str::from_utf8(&self.notes.name[..self.notes.len]).unwrap_or("");
			clipped(c, 115, 626, 1350, s);
			super::super::dialog::field(c, 95, 555, 1430, 105);
			if let Some(msg) = self.notes.message {
				label(c, 115, 720, msg);
			}
			button(c, 80, 766, 330, "Cancel");
			button(c, 650, 766, 320, "Clear");
			super::super::dialog::primary(c, 1160, 766, 350, "Rename");
			keyboard::draw(c, self.notes.layout);
			return;
		}
		super::super::dialog::surface(c, 200, 365, 1220, 665);
		outline(c, 265, 448, 290, 319);
		self.notes.valid = self.preview_note(id);
		if self.notes.valid {
			c.preview(284, 453, 252, 308, &self.thumbnail);
		} else {
			label(c, 288, 609, "Unavailable");
		}
		// Always show the full ASCII name before destructive confirmation.
		for (i, part) in name.as_str().as_bytes().chunks(20).enumerate() {
			label(
				c,
				615,
				433 + i as i32 * 48,
				core::str::from_utf8(part).unwrap_or("?"),
			);
		}
		let mut info = Line::new();
		let _ = write!(
			info,
			"{} bytes   /   {}",
			row.bytes,
			if !self.notes.valid {
				"Read error"
			} else if row.saved != 0 {
				"Local library"
			} else {
				"Saved draft"
			}
		);
		label(c, 615, 590, info.as_str());

		head(c, 615, 687, "Delete permanently?");
		label(c, 615, 767, "This cannot be undone.");
		super::super::dialog::primary(c, 983, 862, 365, "Cancel");
		if self.notes.valid {
			button(c, 570, 862, 300, "Delete");
		}
	}
	pub(super) fn note_dialog_tap(&mut self, x: i32, y: i32, page: Page) -> Action {
		let id = self.notes.id;
		match self.notes.dialog.unwrap() {
			Dialog::Delete => {
				if self.notes.valid
					&& !self.notes.local
					&& (570..870).contains(&x)
					&& (862..968).contains(&y)
				{
					self.manage_note(5);
				} else {
					self.notes.dialog = Some(Dialog::Menu);
				}
			}
			Dialog::Rename => {
				if (766..872).contains(&y) && (1160..1510).contains(&x) {
					self.manage_note(1);
				} else if (766..872).contains(&y) && x <= 410 {
					self.notes.dialog = Some(Dialog::Menu);
				} else if (766..872).contains(&y) && (650..970).contains(&x) {
					self.notes.len = 0;
				} else if let Some(key) = keyboard::hit(self.notes.layout, x, y) {
					let n = &mut self.notes;
					n.message = None;
					match key {
						Key::Back => n.len = n.len.saturating_sub(1),
						Key::Shift => n.layout = usize::from(n.layout != 1),
						Key::Symbols => n.layout = if n.layout == 2 { 0 } else { 2 },
						Key::Char(v) if n.len < n.name.len() => {
							n.name[n.len] = v;
							n.len += 1;
						}
						_ => {}
					}
				}
			}
			Dialog::Menu => {
				let left = self.notes.left();
				if !(left..left + WIDTH).contains(&x)
					|| !(TOP..FIRST + ROW * self.notes.rows() + 12).contains(&y)
				{
					self.notes.dialog = None;
				} else if y >= FIRST {
					let i = (y - FIRST) / ROW;
					match i {
						0 => return self.select_draft(id, page),
						1 => {
							let name = self.note_name(id);
							let bytes = name.as_str().as_bytes();
							self.notes.len = bytes.len();
							self.notes.name[..bytes.len()].copy_from_slice(bytes);
							self.notes.layout = 0;
							self.notes.dialog = Some(Dialog::Rename);
						}
						2 | 3 => self.manage_note(i as u32),
						4 if !self.notes.local => self.manage_note(4),
						4 => {
							self.notes.message =
								Some(cloud::export(id as i32, self.notes.list.revision));
							self.notes.dialog = None;
						}
						5 if !self.notes.local => {
							self.notes.dialog = Some(Dialog::Delete);
							self.notes.valid = false;
						}
						_ => {}
					}
				}
			}
		}
		Action::Show(page)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn draft_commands_and_safety() {
		assert!(LABEL.width("Saved draft  /  4096 KB", 1) < WIDTH - 55);
		assert!(LABEL.width("Save to Library", 1) < WIDTH - 115);
		let mut shell = Shell::new();
		shell.draft_mask = 5;
		shell.notes.list.rows[2].pin = 1;
		shell.draft_menu();
		assert_eq!(shell.ordered(0), Some(2));
		let p = Page::Dashboard;
		let mut pixels = vec![0; 1620 * 2160];
		let mut c = Canvas::new(&mut pixels, 1620, 2160);
		let mut render = |s: &mut Shell, n: &str| {
			c.clear();
			s.gallery(&mut c);
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut out = b"P5\n1620 2160\n255\n".to_vec();
				out.extend(c.pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/{n}.pgm"), out).unwrap();
			}
		};
		shell.gallery_tap(334 + gallery::CARD, 790, p);
		assert_eq!(shell.notes.id, 0);
		shell.gallery_tap(1340, 590, p);
		assert!(shell.notes.dialog.is_none());
		assert_eq!(shell.gallery_tap(334, 790, p), Action::Show(p));
		assert_eq!(shell.notes.id, 2);
		render(&mut shell, "draft-menu");
		shell.gallery_tap(334, FIRST + ROW + 40, p);
		render(&mut shell, "draft-rename");
		shell.gallery_tap(800, 825, p);
		assert_eq!(shell.notes.len, 0);
		shell.gallery_tap(1300, 825, p);
		assert!(shell.notes.dialog == Some(Dialog::Rename));
		shell.gallery_tap(200, 825, p);
		shell.gallery_tap(334, FIRST + 5 * ROW + 40, p);
		assert!(shell.notes.dialog == Some(Dialog::Delete));
		render(&mut shell, "draft-delete");
		// A repeated Delete tap cancels, never the confirmation.
		shell.gallery_tap(334, FIRST + 5 * ROW + 40, p);
		assert!(shell.notes.dialog == Some(Dialog::Menu));
		assert_eq!(shell.gallery_tap(334, FIRST + 40, p), Action::Write);
		assert_eq!(shell.draft_slot, 2);
		shell.draft_mask = 2;
		shell.notes.list.saved = 1;
		assert_eq!(shell.new_draft(p), Action::Write);
		assert_eq!(shell.draft_slot, 2);
	}
}
