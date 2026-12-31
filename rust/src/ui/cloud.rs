// The keyboard belongs to the pen event loop. Network I/O is queued in Zephyr.
use super::{
	canvas::Canvas,
	desk::{body, button, label},
	keyboard::{self, Key},
	screens::Line,
};
use core::fmt::Write;
#[cfg(not(test))]
unsafe extern "C" {
	fn cloud_details(i: u32, out: *mut u32);
	fn cloud_progress(p: *mut i32);
	fn cloud_info(p: *mut i32);
	fn cloud_kind(i: u32) -> u32;
	fn cloud_row(i: u32, s: *mut u8) -> i32;

	fn cloud_edit(i: u32, op: i32) -> i32;
	fn cloud_start(code: *const u8, len: i32) -> i32;
}
pub(super) fn state() -> [i32; 6] {
	#[cfg(not(test))]
	{
		let mut data = [0; 6];
		unsafe { cloud_info(data.as_mut_ptr()) };
		data
	}
	#[cfg(test)]
	{
		[1, 0, 0, 0, 0, 0]
	}
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Form {
	code: [u8; 16],
	page: u8,
	parent: u8,
	key: usize,
	result: i32,
	host: [[u8; 32]; 3],
	len: usize,
	layout: usize,
	length: usize,
	shift: bool,
	offset: usize,
	confirm: Option<(usize, i32)>,
}
impl core::fmt::Debug for Form {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.write_str("Cloud")
	}
}
pub(super) fn row(i: usize) -> ([u8; 96], i32) {
	#[cfg(not(test))]
	{
		let mut data = [0; 96];
		let flags = unsafe { cloud_row(i as u32, data.as_mut_ptr()) };
		(data, flags)
	}
	#[cfg(test)]
	{
		let _ = i;
		([0; 96], -1)
	}
}
pub(super) fn kind(i: usize) -> u32 {
	#[cfg(not(test))]
	unsafe {
		cloud_kind(i as u32)
	}
	#[cfg(test)]
	{
		let _ = i;
		0
	}
}
impl Form {
	pub fn at(index: usize) -> Self {
		Self {
			offset: index,
			page: 12,
			..Self::default()
		}
	}

	fn listing(&self, count: i32) -> ([usize; 5], usize) {
		let mut rows = [usize::MAX; 5];
		let mut len = 0;
		for i in 0..count.max(0) as usize {
			if self.page == 6 && row(i).1 & (4 | 8 | 16) == 0 {
				continue;
			}
			if len >= self.offset && len < self.offset + 5 {
				rows[len - self.offset] = i;
			}
			len += 1;
		}
		(rows, len)
	}
	fn document_tap(&mut self, x: i32, y: i32) {
		let [phase, _, _, paired, count, busy] = state();
		if busy != 0 || phase <= -2 || phase == 0 {
			return;
		}
		if paired != 0 && (850..1810).contains(&y) {
			let (rows, count) = self.listing(count);
			if y >= 1650 {
				self.confirm = None;
				if x < 810 {
					self.offset = self.offset.saturating_sub(5);
				} else if self.offset + 5 < count {
					self.offset += 5;
				}
				return;
			}
			let i = rows[(y - 850) as usize / 160];
			if i == usize::MAX {
				return;
			}
			let (_, flags) = row(i);
			if flags < 0 || flags & 16 != 0 {
				return;
			}
			let op = if flags & 4 != 0 {
				if x < 810 { 2 } else { 3 }
			} else if self.page == 12 && flags & 2 == 0 {
				1
			} else {
				return;
			};
			if self.confirm == Some((i, op)) {
				#[cfg(not(test))]
				unsafe {
					cloud_edit(i as u32, op);
				}
				self.confirm = None;
			} else {
				self.confirm = Some((i, op));
			}
			return;
		}
		if paired == 0 {
			match keyboard::hit(self.shift as usize, x, y) {
				Some(Key::Char(v)) if v.is_ascii_alphanumeric() && self.length < 16 => {
					self.code[self.length] = v;
					self.length += 1;
					self.shift = false;
				}
				Some(Key::Shift) => self.shift = !self.shift,
				Some(Key::Back) if self.length > 0 => {
					self.length -= 1;
					self.code[self.length] = 0;
				}
				_ => {}
			}
		}
		if (1820..1950).contains(&y) && (paired != 0 || self.length > 0) {
			#[cfg(not(test))]
			unsafe {
				cloud_start(self.code.as_ptr(), self.length as i32);
			}
			*self = Self::default();
		}
	}
	fn draw_documents(&self, c: &mut Canvas) {
		let [phase, err, http, paired, count, busy] = state();
		let msg = match phase {
			-3 => "Cloud unavailable in this build",
			-2 => "Secure storage unavailable",
			-1 if err == -100 => "Connect to Wi-Fi first",
			-1 if http == 401 => "Access denied",
			-1 if http == 412 => "Library changed. Sync again",
			-1 if matches!(err, -95 | -134) => "Local only: incomplete stroke history",
			-1 if err == -61 => "Open a saved note first",
			-1 if err == -27 => "Note exceeds size limit",
			-1 if err == -28 => "Local storage full",

			0 => "Starting secure storage",
			1 if paired == 0 => "Enter your one-time code",
			1 => "Device linked",
			2 => "Checking time",
			3 => "Linking device",
			4 => "Securing token",
			5 => "Signing in",
			6 => "Reading library",
			7 => "Downloading documents",
			8 => "Publishing changes",
			9 => "Sync complete",
			10 => "Local library updated",
			-1 if err == -17 => "Conflict. Review both versions",
			-1 => "Sync stopped",
			_ => "Working",
		};
		body(
			c,
			crate::ui::EDGE,
			665,
			if snapshot(-1).0[53] < 0 {
				"Saving history locally..."
			} else {
				msg
			},
		);
		if err != 0 {
			let mut line = Line::new();
			let _ = write!(line, "Error {}", err);
			if http > 0 {
				let _ = write!(line, "    HTTP {}", http);
			}
			label(c, crate::ui::EDGE, 734, line.as_str());
		}
		if phase <= -2 || phase == 0 {
			return;
		}
		if paired == 0 && self.page != 11 {
			label(c, crate::ui::EDGE, 840, "Link in Account & HTTPS server");
			return;
		}
		if paired == 0 && busy == 0 {
			super::dialog::field(c, crate::ui::EDGE, 770, crate::ui::INNER, 120);
			for i in 0..self.length {
				c.fill_rect(110 + i as i32 * 48, 820, 20, 20, 255);
			}
			keyboard::draw(c, self.shift as usize);
			label(
				c,
				crate::ui::EDGE,
				1720,
				"Use a new device code from rmfakecloud.",
			);
			super::dialog::primary(c, crate::ui::EDGE, 1820, crate::ui::INNER, "Link device");
		} else if paired != 0 {
			let (rows, count) = self.listing(count);
			let mut l = Line::new();
			if phase == 7 {
				#[cfg(not(test))]
				{
					let mut p = [0; 2];
					unsafe {
						cloud_progress(p.as_mut_ptr());
					}
					let _ = write!(l, "{} / {} documents", p[0], p[1]);
				}
			} else {
				let _ = write!(l, "{} documents", count);
			}
			label(c, crate::ui::EDGE, 813, l.as_str());
			if self.result != 0 {
				label(c, 780, 813, "Change failed");
			} else if self.page == 8 {
				label(c, 780, 813, "Tap to include or skip");
			}
			if count == 0 {
				body(
					c,
					crate::ui::EDGE,
					1000,
					if self.page == 6 {
						"Nothing pending"
					} else {
						"No files yet"
					},
				);
			}
			for (j, i) in rows.into_iter().enumerate() {
				if i == usize::MAX {
					break;
				}
				let (name, flags) = row(i);
				if flags < 0 {
					break;
				}
				let n = name.iter().position(|v| *v == 0).unwrap_or(96);
				let title = super::library::shortened(&name[..n], i32::MAX);
				let selection = (self.page == 8).then(|| snapshot(i as i32).0[24]);
				#[cfg(not(test))]
				let bytes = {
					let mut fields = [0u32; 3];
					unsafe { cloud_details(i as u32, fields.as_mut_ptr()) };
					fields[1]
				};
				#[cfg(test)]
				let bytes = 0;
				let detail = if self.page == 8 {
					match selection.unwrap_or_default() {
						1 => "Skipped",
						2 => "Parent folder skipped",
						_ => "Included",
					}
				} else if let Some((id, op)) = self.confirm
					&& id == i
				{
					match op {
						2 => "Tap left again to use server version",
						3 => "Tap right again to reapply local star",
						_ => "Tap again to toggle favorite",
					}
				} else if flags & 16 != 0 {
					"Missing on server. Local copy kept"
				} else if flags & 4 != 0 {
					"Conflict     Left: server     Right: reapply star"
				} else if flags & 2 != 0 {
					"Partial copy"
				} else if flags & 8 != 0 {
					if flags & 1 != 0 {
						"Favorite  /  Pending upload"
					} else {
						"Pending upload"
					}
				} else if flags & 1 != 0 {
					"Favorite"
				} else {
					"On device"
				};
				super::cloud_rows::document(c, j, title, kind(i), bytes, detail, selection);
			}
			if count > 5 {
				let mut pages = Line::new();
				let _ = write!(pages, "{} / {}", self.offset / 5 + 1, (count + 4) / 5);
				super::text::draw_centered(
					&super::text::LABEL,
					c,
					810,
					1725,
					pages.as_str(),
					0,
					255,
				);
			}
			if self.offset > 0 {
				button(c, crate::ui::EDGE, 1660, 660, "Previous");
			}
			if self.offset + 5 < count {
				button(c, 870, 1660, 660, "Next");
			}
			if busy == 0 {
				button(
					c,
					crate::ui::EDGE,
					1820,
					crate::ui::INNER,
					if self.page == 8 {
						"Review queue"
					} else if snapshot(-1).0[19] != 0 || snapshot(-1).0[2] != 0 {
						"Download now"
					} else {
						"Sync now"
					},
				);
			}
		}
	}
}
#[cfg(not(test))]
unsafe extern "C" {
	fn sync_state(p: *mut i32, h: *mut u8, index: i32);
	fn sync_set(key: i32, value: i32, text: *const u8, len: i32) -> i32;
	fn sync_export(index: i32, rev: u32) -> i32;
}
fn snapshot(index: i32) -> ([i32; 54], [u8; 96]) {
	#[cfg(not(test))]
	{
		let mut p = [0; 54];
		let mut host = [0; 96];
		unsafe { sync_state(p.as_mut_ptr(), host.as_mut_ptr(), index) };
		(p, host)
	}
	#[cfg(test)]
	{
		let _ = index;
		([0; 54], [0; 96])
	}
}
// Quick settings shares the persisted pause flag with Cloud & Sync.
// Resuming never queues an immediate exchange or changes its direction.
pub(crate) fn quick_status(online: bool) -> (Option<bool>, &'static str) {
	let facts = state();
	let flags = snapshot(-1).0;
	quick_detail(online, facts, &flags)
}
fn quick_detail(
	online: bool,
	[phase, err, _, paired, _, busy]: [i32; 6],
	p: &[i32; 54],
) -> (Option<bool>, &'static str) {
	if phase <= 0 {
		return (None, "Unavailable");
	}
	if paired == 0 {
		return (None, "Not linked");
	}
	if p[18] != 0 {
		return (None, "Syncing...");
	}
	if busy != 0 {
		return (None, "Busy");
	}
	if p[0] != 0 {
		return (Some(false), "Paused");
	}
	let detail = if p[22] > 0 {
		"Conflicts"
	} else if err != 0 || p[53] < 0 || (p[28] != 0 && p[29] != 0) {
		"Check history"
	} else if !online {
		"Offline"
	} else if p[1] == 0 {
		"Manual"
	} else if p[28] != 0 {
		"Last sync OK"
	} else if p[19] != 0 || p[2] != 0 {
		"Download only"
	} else {
		"Scheduled"
	};
	(Some(true), detail)
}
#[test]
fn quick_sync_states() {
	let mut p = [0; 54];
	let ready = [1, 0, 0, 1, 37, 0];
	p[1] = 1;
	p[19] = 1;
	assert_eq!(quick_detail(true, ready, &p), (Some(true), "Download only"));
	p[28] = 17;
	assert_eq!(quick_detail(true, ready, &p), (Some(true), "Last sync OK"));
	assert_eq!(quick_detail(false, ready, &p), (Some(true), "Offline"));
	p[0] = 1;
	assert_eq!(quick_detail(true, ready, &p), (Some(false), "Paused"));
	p[18] = 1;
	assert_eq!(quick_detail(true, ready, &p), (None, "Syncing..."));
	p[18] = 0;
	p[0] = 0;
	p[22] = 1;
	assert_eq!(quick_detail(true, ready, &p), (Some(true), "Conflicts"));
}
pub(crate) fn toggle_quick() -> &'static str {
	let (enabled, reason) = quick_status(false);
	let Some(on) = enabled else {
		return reason;
	};
	let mut f = Form::default();
	f.change(0, i32::from(on));
	match f.result {
		0 => "",
		-16 => "Sync busy. Try again",
		_ => "Could not save sync setting",
	}
}
pub(super) fn export_block(index: i32) -> Option<&'static str> {
	let p = snapshot(-1).0;
	if p[19] != 0 || p[2] != 0 {
		Some("Read only. Uploads are disabled.")
	} else if p[if index < 0 { 12 } else { 11 }] == 0 {
		Some("Enable exports in Cloud & Sync.")
	} else {
		None
	}
}
pub(super) fn export(index: i32, rev: u32) -> &'static str {
	#[cfg(not(test))]
	let result = {
		if let Some(msg) = export_block(index) {
			return msg;
		}
		unsafe { sync_export(index, rev) }
	};
	#[cfg(test)]
	let result = {
		let _ = (index, rev);
		0
	};
	match result {
		0 => "Preparing copy. Check Cloud & Sync",
		-1 => "Enable exports in Cloud & Sync",
		_ => "Check link or wait for sync",
	}
}
const HUB: [&str; 8] = [
	"Account & HTTPS server",
	"Sync mode & schedule",
	"Content & exports",
	"Wi-Fi & power",
	"Local storage",
	"Queue & conflicts",
	"History",
	"Files & folders",
];
const NAMES: [&str; 16] = [
	"Pause sync",
	"Run automatically",
	"Direction",
	"Skip notebooks",
	"Skip PDFs",
	"Skip EPUBs",
	"Catalog only",
	"Max document size",
	"Min battery for auto",
	"Keep free for edits",
	"Allow auto while asleep",
	"Local note copies",
	"PDF ink copies",
	"On Wi-Fi reconnect",
	"Retry limit",
	"Favorites only",
];
fn choices(k: usize) -> &'static [&'static str] {
	match k {
		1 => &["Manual", "5 min", "15 min", "30 min", "1 hour"],
		2 => &["Two-way", "Download only"],
		7 => &["No limit", "64 KiB", "256 KiB", "1 MiB", "4 MiB"],
		8 => &["Any", "10%", "25%", "50%"],
		9 => &["None", "64 KiB", "256 KiB", "1 MiB"],
		14 => &["None", "Once", "3 times", "5 times"],
		_ => &["Off", "On"],
	}
}
fn keys(page: u8) -> &'static [usize] {
	match page {
		2 => &[0, 1, 2, 14],
		3 => &[3, 4, 5, 15, 11, 12],
		4 => &[8, 10, 13],
		5 => &[6, 7, 9],
		_ => &[],
	}
}
impl Form {
	pub fn account() -> Self { Self { page: 1, ..Self::default() } }
	pub fn back_title(&self) -> &'static str {
		match self.page {
			0 => "Settings",
			9 | 11 => HUB[0],
			10 => HUB[self.parent as usize - 1],
			_ => "Cloud & Sync",
		}
	}
	pub fn nested(&self) -> bool {
		self.page != 0
	}
	pub fn back(&mut self) {
		let page = match self.page {
			9 | 11 => 1,
			10 => self.parent,
			_ => 0,
		};
		*self = Self {
			page,
			..Self::default()
		};
	}
	pub fn title(&self) -> &'static str {
		match self.page {
			1..=8 => HUB[self.page as usize - 1],
			9 => "Add HTTPS server",
			10 => NAMES[self.key],
			11 => "Link device",
			12 => "Document sync",
			_ => "Cloud & Sync",
		}
	}
	fn change(&mut self, key: i32, v: i32) {
		#[cfg(not(test))]
		{
			self.result =
				unsafe { sync_set(key, v, self.host.as_flattened().as_ptr(), self.len as i32) };
		}
		#[cfg(test)]
		{
			let _ = (key, v);
			self.result = 0;
		}
	}
	fn command(&mut self, key: i32, v: i32) {
		if self.confirm == Some((usize::MAX, key)) {
			self.change(key, v);
			self.confirm = None;
		} else {
			self.confirm = Some((usize::MAX, key));
		}
	}
	pub fn tap(&mut self, x: i32, y: i32) {
		let [phase, _, _, paired, _, busy] = state();
		if phase <= -2 || phase == 0 {
			return;
		}
		self.result = 0;
		let (p, _) = snapshot(-1);
		if self.page == 11 {
			if paired != 0 {
				self.back();
				return;
			}
			self.document_tap(x, y);
			return;
		}
		if self.page == 6 || self.page == 12 || self.page == 8 {
			if paired == 0 {
				self.page = 1;
				return;
			}
			if y >= 1820 && y < 1950 && self.page == 8 {
				self.page = 6;
				self.offset = 0;
				self.confirm = None;
				return;
			}
			if self.page == 8 && (850..1650).contains(&y) {
				if busy != 0 {
					self.result = -16;
					return;
				}
				let i = self.offset + (y - 850) as usize / 160;
				if row(i).1 >= 0 {
					self.change(16, i as i32);
				}
				return;
			}
			if busy == 0 && paired != 0 && y >= 850 {
				self.document_tap(x, y);
			}
			return;
		}
		if self.page == 9 {
			match keyboard::hit(self.layout, x, y) {
				Some(Key::Symbols) => self.layout = if self.layout == 2 { 0 } else { 2 },
				Some(Key::Back) => {
					self.len = self.len.saturating_sub(1);
					self.confirm = None;
				}
				Some(Key::Char(v))
					if self.len < 95 && (v.is_ascii_alphanumeric() || v == b'.' || v == b'-') =>
				{
					self.host.as_flattened_mut()[self.len] = v.to_ascii_lowercase();
					self.len += 1;
					self.confirm = None;
				}
				_ => {}
			}
			if (1820..1950).contains(&y) && self.len > 0 {
				self.command(17, 1);
				if self.confirm.is_none() && self.result == 0 {
					self.back();
				}
			}
			return;
		}
		if (1820..1950).contains(&y) {
			match self.page {
				0 if p[18] != 0 => self.change(20, 0),
				0 if paired == 0 => self.page = 1,
				0 if busy == 0 && p[0] == 0 => {
					#[cfg(not(test))]
					unsafe {
						self.result = cloud_start(self.code.as_ptr(), 0);
					}
				}
				0 if p[0] != 0 => self.change(0, 0),
				2 => self.command(19, 0),
				7 => self.command(18, 0),
				3 => self.page = 8,
				_ => {}
			}
			return;
		}
		if !(790..1790).contains(&y) {
			return;
		}
		let i = ((y - 790) / 125) as usize;
		match self.page {
			0 => {
				self.page = 1 + i as u8;
				self.confirm = None;
			}
			1 => match i {
				3 if paired == 0 && (p[19] == 0 || super::setup::caps() & 4 != 0) => self.page = 11,
				4 if p[52] != 0 => {
					if p[25] == 0 {
						self.page = 9;
					} else {
						self.command(17, 1 - p[17]);
					}
				}
				_ => {}
			},
			10 => {
				if i < choices(self.key).len() {
					self.change(self.key as i32, i as i32);
					if self.result == 0 {
						self.back();
					}
				}
			}
			_ => {
				if let Some(&key) = keys(self.page).get(i) {
					self.key = key;
					self.parent = self.page;
					self.page = 10;
					self.confirm = None;
				}
			}
		}
	}
	pub fn draw(&self, c: &mut Canvas) {
		let [phase, err, http, paired, _, busy] = state();
		if phase <= -2
			|| phase == 0
			|| self.page == 11
			|| self.page == 6
			|| self.page == 12
			|| self.page == 8
		{
			self.draw_documents(c);
			return;
		}
		let (p, host) = snapshot(-1);
		let mut line = Line::new();
		if p[53] < 0 {
			let _ = write!(line, "History pending. Retrying local save");
		} else if self.result != 0 {
			let _ = write!(
				line,
				"{}",
				match self.result {
					-16 => "Sync busy. Try again shortly",
					-22 => "Check the server name",
					-1 => "Server address already assigned",
					_ => "Could not save. Try again",
				}
			);
		} else if p[16] != p[17] {
			let _ = write!(line, "Server changes at next boot");
		} else if busy != 0 {
			let _ = write!(line, "Working...");
		} else if p[0] != 0 {
			let _ = write!(line, "Sync paused");
		} else if err != 0 {
			let _ = write!(
				line,
				"{}",
				match (err, http) {
					(_, 401) => "Access denied. Check account",
					(-116, _) => "Timed out. Try again",
					(-17, _) => "Review conflicts in the queue",
					(-28, _) => "Storage full. Check Local storage",
					_ => "Sync stopped. See History",
				}
			);
		} else if phase == 10 {
			let _ = write!(line, "Local library updated");
		} else if phase == 9 {
			let _ = write!(line, "Sync complete");
		} else {
			let _ = write!(
				line,
				"{}",
				if paired != 0 {
					"Device linked"
				} else {
					"Not linked"
				}
			);
		}
		body(c, crate::ui::EDGE, 638, line.as_str());
		let mut info = Line::new();
		let _ = write!(
			info,
			"{} pending   /   {} conflicts   /   {} KiB free",
			p[21], p[22], p[20]
		);
		label(c, crate::ui::EDGE, 724, info.as_str());
		if self.page == 9 {
			super::dialog::field(c, crate::ui::EDGE, 746, crate::ui::INNER, 162);
			for (i, s) in self.host.as_flattened()[..self.len].chunks(32).enumerate() {
				label(
					c,
					116,
					788 + i as i32 * 50,
					core::str::from_utf8(s).unwrap_or(""),
				);
			}
			keyboard::draw(c, self.layout);
			label(
				c,
				crate::ui::EDGE,
				1710,
				"Hostname only. HTTPS / 443. Separate account.",
			);
			label(
				c,
				crate::ui::EDGE,
				1770,
				"This address is fixed once confirmed.",
			);
			super::dialog::primary(
				c,
				crate::ui::EDGE,
				1820,
				crate::ui::INNER,
				if self.confirm.is_some() {
					"Confirm new server"
				} else {
					"Use on next boot"
				},
			);
			return;
		}
		let mut item = |i: usize, name: &str, value: &str| {
			super::cloud_rows::setting(c, self.page, i, name, value)
		};
		match self.page {
			0 => {
				for (i, name) in HUB.iter().enumerate() {
					item(
						i,
						name,
						match i {
							0 if p[19] != 0 => "Read only",
							1 => choices(1)[p[1] as usize],
							5 if p[22] > 0 => "Review",
							5 if p[21] > 0 => "Pending",
							4 if p[6] != 0 => "Catalog only",
							6 if p[28] != 0 && p[29] == 0 => "Completed",
							6 if p[28] != 0 => "Stopped",
							_ => ">",
						},
					);
				}
				button(
					c,
					crate::ui::EDGE,
					1820,
					crate::ui::INNER,
					if p[18] != 0 {
						"Stop sync"
					} else if paired == 0 {
						"Account"
					} else if p[0] != 0 {
						"Resume sync"
					} else if busy != 0 {
						"Busy"
					} else if p[19] != 0 || p[2] != 0 {
						"Download now"
					} else {
						"Sync now"
					},
				);
			}
			1 => {
				let n = host.iter().position(|v| *v == 0).unwrap_or(96);
				for (i, part) in host[..n].chunks(32).enumerate() {
					item(i, core::str::from_utf8(part).unwrap_or(""), "");
				}
				item(
					3,
					if paired != 0 {
						"Device linked"
					} else if p[19] != 0 && super::setup::caps() & 4 == 0 {
						"Link unavailable"
					} else {
						"Link with code"
					},
					"HTTPS / 443",
				);
				if p[52] != 0 {
					item(
						4,
						if self.confirm.is_some() {
							"Confirm change"
						} else if p[25] == 0 {
							"Add server"
						} else if p[17] != 0 {
							"Use primary"
						} else {
							"Use alternate"
						},
						"Next boot",
					);
				}
				label(
					c,
					crate::ui::EDGE,
					1550,
					"Each server has its own token and files.",
				);
				label(
					c,
					crate::ui::EDGE,
					1620,
					"TLS verification required. No cloud deletions.",
				);
			}
			7 => {
				for i in 0..6 {
					let v = &p[28 + i * 4..];
					if v[0] == 0 {
						if i == 0 {
							body(c, 100, 885, "No sync attempts yet");
						}
						break;
					}
					super::cloud_rows::history(c, i, v);
				}
				button(
					c,
					crate::ui::EDGE,
					1820,
					crate::ui::INNER,
					if self.confirm.is_some() {
						"Confirm clear"
					} else {
						"Clear history"
					},
				);
			}
			10 => {
				for (i, name) in choices(self.key).iter().enumerate() {
					item(
						i,
						name,
						if p[self.key] == i as i32 {
							"Selected"
						} else {
							""
						},
					);
				}
			}
			_ => {
				for (i, &k) in keys(self.page).iter().enumerate() {
					item(i, NAMES[k], choices(k)[p[k] as usize]);
				}
				match self.page {
					2 => {
						label(
							c,
							crate::ui::EDGE,
							1480,
							"Automatic sync stops on conflict.",
						);
						label(c, crate::ui::EDGE, 1560, "Retries use increasing delays.");
						button(
							c,
							crate::ui::EDGE,
							1820,
							crate::ui::INNER,
							if self.confirm.is_some() {
								"Confirm reset"
							} else {
								"Reset sync options"
							},
						);
					}
					3 => {
						label(
							c,
							crate::ui::EDGE,
							1630,
							"Choose copies in Local notes or a PDF.",
						);
						label(
							c,
							crate::ui::EDGE,
							1700,
							"Drafts stay local. Existing copies are kept.",
						);
						button(
							c,
							crate::ui::EDGE,
							1820,
							crate::ui::INNER,
							"Files & folders",
						);
					}
					4 => {
						label(
							c,
							crate::ui::EDGE,
							1310,
							"Automatic sync requires Wi-Fi and a schedule.",
						);
						let mut t = Line::new();
						let _ = write!(t, "Failed attempts: {}", p[27]);
						label(c, crate::ui::EDGE, 1410, t.as_str());
					}
					5 => {
						let mut t = Line::new();
						let _ = write!(t, "{} partial copies. Cached files are kept.", p[23]);
						label(c, crate::ui::EDGE, 1360, t.as_str());
					}
					_ => {}
				}
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn sync_navigation() {
		let mut f = Form::default();
		let mut pixels = vec![0; 1620 * 2160];
		for i in 0..8 {
			f.tap(180, 840 + i * 125);
			assert_eq!(f.page, i as u8 + 1);
			f.draw(&mut Canvas::new(&mut pixels, 1620, 2160));
			if !keys(f.page).is_empty() {
				f.tap(200, 850);
				assert_eq!(f.page, 10);
				f.back();
				assert_eq!(f.page, i as u8 + 1);
			}
			f.back();
			assert_eq!(f.page, 0);
		}
	}
	#[test]
	fn render_sync_rows() {
		let mut pixels = vec![0; 1620 * 2160];
		for name in ["files", "history", "hub"] {
			let mut c = Canvas::new(&mut pixels, 1620, 2160);
			c.clear();
			let title = match name {
				"files" => "Files & folders",
				"history" => "History",
				_ => "Cloud & Sync",
			};
			super::super::text::BOLD.draw(&mut c, crate::ui::EDGE, 445, title, 0, 255);
			if name == "files" {
				body(&mut c, crate::ui::EDGE, 665, "Device linked");
				label(&mut c, crate::ui::EDGE, 813, "5 documents");
				label(&mut c, 780, 813, "Tap to include or skip");
				for (j, t) in [
					"Fieldwork",
					"Project notebook",
					"A very long PDF title with a description and a date that will need truncation",
					"Reading list",
					"Sketches",
				]
				.iter()
				.enumerate()
				{
					super::super::cloud_rows::document(
						&mut c,
						j,
						t,
						[1, 2, 3, 4, 2][j],
						234567,
						[
							"Included",
							"Skipped",
							"Parent folder skipped",
							"Included",
							"Included",
						][j],
						Some([0, 1, 2, 0, 0][j]),
					);
				}
			} else if name == "history" {
				for i in 0..6 {
					super::super::cloud_rows::history(
						&mut c,
						i,
						&[
							1797516100 - 300 * i as i32,
							if i == 2 { -116 } else { 0 },
							if i == 2 { 0 } else { 200 },
							if i == 2 { 65536 } else { 65573 },
						],
					);
				}
			} else {
				Form::default().draw(&mut c);
			}
			assert!(
				pixels
					.chunks_exact(1620)
					.any(|line| line[24..1596].iter().all(|v| *v != 0)),
				"{name} has no full-width rule"
			);
			for line in pixels.chunks_exact(1620) {
				assert!(
					line[..crate::ui::EDGE as usize]
						.iter()
						.chain(&line[crate::ui::RIGHT as usize..])
						.all(|v| *v == 0),
					"{name} margin"
				);
			}
			if let Ok(dir) = std::env::var("ZM_RENDER") {
				let mut bytes = b"P5\n1620 2160\n255\n".to_vec();
				bytes.extend(pixels.iter().map(|&v| 255 - v));
				std::fs::write(format!("{dir}/sync-{name}.pgm"), bytes).unwrap();
			}
		}
	}
	#[test]
	fn masked_code() {
		let mut f = Form {
			page: 11,
			..Form::default()
		};
		f.tap(120, 970);
		f.tap(160, 1410);
		f.tap(174, 1120);
		assert_eq!(&f.code[..2], b"1Q");
		f.tap(1460, 1410);
		assert_eq!(f.code[1], 0);
		f.tap(800, 1850);
		assert_eq!(f, Form::default());
	}
}

impl Form {
	pub(crate) fn layout(&self) -> super::layout::View {
		use super::layout::View::*;
		if self.confirm.is_some() {
			return CloudConfirm;
		}
		[
			Cloud,
			Servers,
			Schedule,
			Transfer,
			SyncPower,
			Storage,
			Conflicts,
			History,
			Files,
			AddServer,
			CloudOption,
			Link,
			SyncDocument,
		]
		.get(self.page as usize)
		.copied()
		.unwrap_or(Cloud)
	}
}
