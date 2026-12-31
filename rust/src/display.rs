//! One owner of the panel for both boot and USB navigation. The C display
//! lock covers the bridge, the PMIC, the battery gauge and all scanout data.
use crate::ui::desk::{self, Action, Live, Radio};
use crate::ui::setup::{self,Effect,Wizard};
use crate::ui::settings::{self, Event, Panel as SettingsPanel};
use crate::ui::workspace::{SPACES, Shell};
use crate::ui::{
	HEIGHT, WIDTH,
	canvas::Canvas,
	encode::WORDS,
	refresh::{Panel, Refresh},
	screens::{self, Info, Page},
	waveform::TABLE_SIZE,
};
use crate::{snvs::Snvs, wdog::Watchdog, zephyr};
use core::cell::UnsafeCell;

use crate::ui::layout::View;
use crate::ui::touch::{self, Control, Event as Gesture, Quick, Touch};
use crate::ui::{
	library::Overlay,
	navigation::{self, Choice, Target, Zoom},
};
// The display lock protects the rotation buffer. Layout borrows it only
// before rotation, never during sleep, scanout or live stroke processing.
unsafe extern "C" {
	fn mirror_watching()->i32;
    fn mirror_pending()->i32;
    fn mirror_poll(src:*const u8,blocked:i32,xy:*mut i32)->i32;
    fn ferrari_screenshot(p: *const u8, flags: u32) -> i32;
	fn launcher_switch() -> i32;
	fn sleep_buffer() -> *mut [u8; WIDTH * HEIGHT];
}
// Run only on the owner thread, after pending physical reports have drained.
fn remote(pixels:&[u8],private:bool)->Option<Gesture>{
    let mut xy=[0i32;4];
    if pixels.len()!=WIDTH*HEIGHT || unsafe{mirror_poll(pixels.as_ptr(),private as i32,xy.as_mut_ptr())}!=1{return None}
    crate::power::activity(zephyr::uptime_ms());
    let [x,y,u,v]=xy;
    let (dx,dy)=(u-x,v-y);
    Some(if dx.abs().max(dy.abs())<48 {Gesture::Tap(x,y)}
    else if dx.abs()>dy.abs(){if dx<0{Gesture::Left}else if x<70{Gesture::Drawer}else{Gesture::Right}}
    else if dy<0{if y>2020{Gesture::Browse}else{Gesture::Up}}else{Gesture::Down})
}
// Capture the composited page before the quick panel and scanout rotation.
fn capture(q: &mut Quick, pixels: &[u8], protected: bool, reading_settings: bool) {
	if !core::mem::take(&mut q.capture) {
		return;
	}
	q.message = if protected || pixels.len() != WIDTH * HEIGHT {
		"Screenshot unavailable"
	} else {
		match unsafe {
			ferrari_screenshot(
				pixels.as_ptr(),
				(q.dir & 1) as u32 | ((reading_settings as u32) << 1),
			)
		} {
			1.. => "Screenshot saved",
			-28 => "Storage full",
			_ => "Screenshot unavailable",
		}
	};
}
fn project(c: &mut Canvas, view: View, offset: (i32, i32)) {
	let ptr = unsafe { sleep_buffer() };
	if !ptr.is_null() {
		view.offset(c, unsafe { &mut *ptr }, offset.0, offset.1);
	}
}
fn apply(c: &mut Canvas, view: View) {
	project(c, view, (0, 0))
}
#[cfg(all(feature="ui-audit",not(feature="library-audit")))]
include!("ui_audit.rs");
#[cfg(feature="library-audit")]
include!("library_audit.rs");
fn writing_view(pdf: bool, local: bool, failed: bool) -> View {
	match (pdf, local, failed) {
		(true, _, true) => View::RetryPdf,
		(false, _, true) => View::RetryNote,
		(true, _, _) => View::Annotate,
		(_, true, _) => View::Local,
		_ => View::Note,
	}
}
struct Display {
	presented_document: Option<(u32, u32)>,
	shell: Shell,
	quick: Quick,
	browser: crate::ui::library::Browser,
	practice: setup::Pad,
	setup: Wizard,
	settings: SettingsPanel,
	picker: crate::ui::wireless::Picker,
	grey: [u8; WIDTH * HEIGHT],
	refresh: Refresh,
	status: Status,
	slot: Option<&'static str>,
	clock: Option<Snvs>,
}

struct Shared(UnsafeCell<Display>);
// SAFETY: all accesses hold ferrari_display_take(), including C callers.
unsafe impl Sync for Shared {}
static DISPLAY: Shared = Shared(UnsafeCell::new(Display {
	presented_document: None,
	shell: Shell::new(),
	quick: Quick::new(),
	browser: crate::ui::library::Browser::new(),
	practice: setup::Pad::new(),
	setup: Wizard::new(),
	settings: SettingsPanel::Index,
	picker: crate::ui::wireless::Picker::new(),
	grey: [0; WIDTH * HEIGHT],
	refresh: Refresh::new(),
	status: Status {
		page: 0,
		error: 0,
		frames: 0,
		draw_ms: 0,
		transfer_ms: 0,
		logo_ms: 0,
	},
	slot: None,
	clock: None,
}));

// Also declared in ferrari.h. Times measure CPU work and submission through
// panel shutdown. Neither counter measures optical response.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Status {
	page: u32,
	error: i32,
	frames: u32,
	draw_ms: u32,
	transfer_ms: u32,
	logo_ms: u32,
}

struct Driver {
	started: Option<i64>,
	frames: u32,
}

impl Panel for Driver {
	fn begin(&mut self) -> Result<(), i32> {
		self.started = Some(zephyr::uptime_ms());
		zephyr::panel_update_begin().map_err(|s| -400 - s)
	}

	fn send(&mut self, frame: &[u32; WORDS], repeat: usize) -> Result<(), i32> {
		zephyr::panel_update_frame(frame, repeat as u32)?;
		self.frames += repeat as u32;
		Ok(())
	}

	fn end(&mut self) -> Result<(), i32> {
		zephyr::panel_update_end()
	}
}

impl Display {
	fn base_layout(&self, page: Page) -> Option<View> {
		match page {
			Page::Settings => Some(self.settings.layout()),
			Page::Wireless => Some(self.picker.layout()),
			_ => self.shell.base_layout(page, &self.browser),
		}
	}
	fn layout_event(&self, page: Page, e: Gesture) -> Option<Gesture> {
		if self.quick.shown || matches!(e, Gesture::Pull(..)) {
			return Some(e);
		}
		if self.shell.choosing_package()
			|| (page == Page::Settings
				&& self.settings == SettingsPanel::Index
				&& !self.shell.modal()
				&& matches!(e,Gesture::Tap(x,y) if Shell::package_button(x,y)))
		{
			return Some(e);
		}
		let layer = self
			.browser
			.overlay
			.layout()
			.or_else(|| self.shell.modal_layout())
			.or_else(|| self.base_layout(page));
		if let Some(view) = layer {
			view.event(e)
		} else {
			Some(e)
		}
	}

	fn control(&mut self, event: Gesture, live: Live) {
		unsafe {
			radio_touch();
		}
		let q = &mut self.quick;
		q.message = "";
		q.capture = false;
		if !q.shown {
			if let Gesture::Pull(x) = event {
				q.place(x);
			}
			q.shown = true;
			unsafe {
				touch_opened();
			}
			return;
		}
		let flight = unsafe { radio_flight() };
		match q.control(event) {
			Control::Close => q.shown = false,
			Control::Light(n) => {
				if unsafe { touch_light(n) } == 0 {
					q.level = n
				} else {
					q.message = "Light unavailable"
				}
			}
			Control::Web => { if crate::ui::touch::web(1,&mut [0;64])<0 { q.message="Web unavailable"; } },
			Control::Screenshot => q.capture = true,
			Control::Sync => q.message = crate::ui::cloud::toggle_quick(),
			Control::Lock => {
				if unsafe { touch_angle(q.locked as i32) } >= 0 {
					q.locked = !q.locked
				} else {
					q.message = "Sensor unavailable"
				}
			}
			Control::Wifi if flight != 0 => q.message = "Turn off airplane mode first",
			Control::Wifi | Control::Flight => {
				let cmd = if q.control(event) == Control::Wifi {
					if (2..=6).contains(&live.radio.wifi) {
						3
					} else {
						53
					}
				} else if flight == 1 {
					52
				} else {
					51
				};
				if unsafe { radio_request(cmd) } != 0 {
					q.message = "Radio busy"
				}
			}
			Control::None => {}
		}
	}

	fn init(&mut self) -> Result<(), i32> {
		// The unpacked table is no longer needed once the two sequences
		// have been validated. Reuse the canvas for that temporary storage.
		self.refresh
			.profile
			.load(zephyr::waveform(), &mut self.grey[..TABLE_SIZE])
			.map_err(|_| -22)?;
		zephyr::logo_fpga().map_err(|s| -100 - s)?;
		zephyr::logo_pmic().map_err(|s| -200 - s)?;
		zephyr::panel_bring_up().map_err(|s| -300 - s)?;
		let snvs = Snvs::new();
		self.slot = Some(snvs.active_slot().unwrap_or("-"));
		self.clock = Some(snvs);
		Ok(())
	}

	fn live(&self) -> Live {
		let mut radio = Radio::default();
		unsafe {
			radio_snapshot(&mut radio);
		}
		Live {
			utc: self.clock.as_ref().map_or(0, Snvs::utc),
			pen: unsafe { ferrari_pen_charge() },
			radio,
		}
	}
	fn show(&mut self, page: Page) -> Result<(), i32> {
		self.paint(page, self.live())
	}
	fn sleep_request(&self) -> u8 {
		match crate::power::request(zephyr::uptime_ms(), settings::idle_minutes()) {
			4 => 0,
			v => v,
		}
	}
	fn sleep(&mut self, reason: u8) -> Result<(), i32> {
		if reason == crate::power::SWITCH {
			unsafe { launcher_switch(); }
			return Ok(());
		}
		crate::ui::touch::web(-1,&mut [0;64]);
		self.quick.shown = false;
		unsafe extern "C" {
			fn ferrari_park(reason: i32) -> i32;

		}
		let mut panel = Driver {
			started: None,
			frames: 0,
		};
		// Only the display owner rotates frames. Its scratch buffer is idle here.
		let scratch = unsafe { sleep_buffer() };
		let card = !scratch.is_null() && settings::get(settings::SCREEN) == 0;
		if card {
			let sheet = unsafe { &mut *scratch };
			let mut c = Canvas::new(sheet, WIDTH, HEIGHT);
			screens::sleep_card(&mut c);
			View::Sleep.draw(&mut c, &mut []);
			self.refresh.present(sheet, &mut panel)?;
		}
		let level = self.quick.level;
		unsafe {
			if !self.quick.locked {
				touch_angle(0);
			}
			for _ in 0..3 {
				if touch_light(0) == 0 {
					break;
				}
			}
			if ferrari_park(reason as i32) == 0 {
				loop {
					match crate::power::request(zephyr::uptime_ms(), 0) {
						1 | 4 | crate::power::SWITCH => break,
						_ => {}
					}
					ferrari_pen_wait(500);
					if ferrari_stopped() != 0 {
						break;
					}
				}
			}
			ferrari_park(0);
			if !self.quick.locked {
				touch_angle(1);
			}
			for _ in 0..3 {
				if touch_light(level) == 0 {
					break;
				}
			}
		}
		crate::power::activity(zephyr::uptime_ms());
		if card {
			self.refresh.present(&self.grey, &mut panel)?;
		}
		Ok(())
	}
	fn paint(&mut self, page: Page, live: Live) -> Result<(), i32> {
		let slot = self.slot.ok_or(-11)?;
		let start = zephyr::uptime_ms();
		let battery = if page == Page::Logo {
			None
		} else {
			zephyr::Battery::read()
		};
		let info = Info {
			charge_percent: battery.map(|b| b.charge_percent),
			voltage_mv: battery.map_or(0, |b| b.voltage_mv),
			uptime_s: (start.max(0) / 1000) as u64,
			slot,
			version: env!("CARGO_PKG_VERSION"),
		};
		let mut canvas = Canvas::new(&mut self.grey, WIDTH, HEIGHT);
		if page == Page::Logo {
			screens::boot_mark(&mut canvas);
		} else if SPACES.contains(&page) && self.browser.showing() {
			if !self.browser.draw_view(&mut canvas)
				|| (self.browser.resume && self.browser.annotatable && !self.quick.shown)
			{
				return Ok(());
			}
			self.shell.document(&mut canvas, &self.browser);
		} else if SPACES.contains(&page) || matches!(page, Page::Settings | Page::Wireless) {
			self.shell.draw(
				&mut canvas,
				page,
				&info,
				live,
				&mut self.browser,
				start,
				self.quick.dir % 2 != 0,
			);
		} else {
			screens::draw_live(&mut canvas, page, &info, live);
		}
		if page == Page::Settings {
			if self.settings == SettingsPanel::Index {
				self.shell.index(&mut canvas, live)
			} else {
				self.settings.draw(&mut canvas, &info, live)
			}
		}

		if page == Page::Wireless {
			self.picker.draw(&mut canvas, live.radio);
		}
		if page != Page::Logo {
			if !self.browser.showing() && SPACES.contains(&page)
				|| matches!(page, Page::Settings | Page::Wireless)
			{
				if !self.shell.docked(page, &self.browser) {
					self.shell.treatment(&mut canvas);
				}
			}
			if page != Page::Logo && !self.browser.showing() {
				let shift = (crate::ui::EDGE - 12).max(0) as usize * WIDTH;
				apply(
					&mut Canvas::new(&mut canvas.pixels[shift..], WIDTH, 60),
					View::Status,
				);
			}
			if let Some(view) = match page {
				Page::Settings => Some(self.settings.layout()),
				Page::Wireless => Some(self.picker.layout()),
				_ => self.shell.base_layout(page, &self.browser),
			} {
				apply(&mut canvas, view)
			}
			self.shell.overlay(&mut canvas, &self.browser);
			if let Some(view) = self.shell.modal_layout() {
				apply(&mut canvas, view)
			}
			self.browser.render_overlay(&mut canvas);
			if let Some(view) = self.browser.overlay.layout() {
				apply(&mut canvas, view)
			}
			if page == Page::Settings && self.settings == SettingsPanel::Index {
				if self.shell.choosing_package() {
					// As in project(), the display thread owns this buffer until rotation.
					let ptr = unsafe { sleep_buffer() };
					if !ptr.is_null() {
						self.shell.package_preview(
							&mut canvas,
							unsafe { &mut *ptr },
							live,
							info.charge_percent,
						);
					}
				} else if !self.shell.modal() {
					self.shell.package_link(&mut canvas);
					if !self.setup.active(){setup::link(&mut canvas)}
				}
			}
			if self.setup.active() && !self.shell.modal() {
				self.setup.draw(&mut canvas, live, self.quick.level);
				if self.setup.practicing(){self.practice.draw(&mut canvas);}
			}
			if self.quick.shown {
				let protected = self.setup.active() || (page == Page::Wireless && self.picker.typing())
					|| (page == Page::Settings && matches!(self.settings, SettingsPanel::Cloud(_)));
				let reading_settings = page == Page::Settings
					&& self.settings == SettingsPanel::Reading
					&& !self.shell.modal()
					&& !self.browser.showing()
					&& self.browser.overlay == Overlay::None;
				capture(&mut self.quick, canvas.pixels, protected, reading_settings);
				self.quick
					.draw(&mut canvas, live, unsafe { radio_flight() });
				project(&mut canvas, View::Quick, self.quick.layout_offset());
			}
			if self.quick.dir != 0 {
				unsafe {
					touch_rotate(self.grey.as_mut_ptr(), self.quick.dir);
				}
			}
		}
		let mut panel = Driver {
			started: None,
			frames: 0,
		};
		// Full is a page-turn preference, never a timer or overlay policy.
		let document = if SPACES.contains(&page) {
			self.browser.rendered_page()
		} else {
			None
		};
		let clean_turn = (self.status.page == Page::Logo as u32 && page != Page::Logo)
			|| settings::get(settings::REFRESH) == 1
				&& (self.status.page != 0 && self.status.page != page as u32
					|| document.is_some() && self.presented_document != document);
		let result = self
			.refresh
			.present_page(&self.grey, &mut panel, clean_turn);
		if result.is_ok() {
			self.presented_document = document;
		}
		let end = zephyr::uptime_ms();
		let begin = panel.started.unwrap_or(end);
		self.status.page = if result.is_ok() { page as u32 } else { 0 };
		self.status.frames = panel.frames;
		self.status.draw_ms = (begin - start) as u32;
		self.status.transfer_ms = (end - begin) as u32;
		self.status.error = result.err().unwrap_or(0);
		if page == Page::Logo {
			self.status.logo_ms = (end - start) as u32;
		}
		result
	}
}

pub fn start(watchdog: &Watchdog) {
	if zephyr::display_take().is_err() {
		return;
	}
	// SAFETY: display lock held until both transfers finish.
	let d = unsafe { &mut *DISPLAY.0.get() };
	if let Err(e) = d.init().and_then(|()| d.show(Page::Logo)) {
		d.status.error = e;
	} else {
		// Use the original splash dwell for incremental, ink-only reveals.
		let start = zephyr::uptime_ms();
		watchdog.kick();
		let mut panel = Driver {
			started: None,
			frames: 0,
		};
		if let Err(e) = d.refresh.unfold(&mut d.grey, &mut panel) {
			d.status.error = e;
		}
		d.status.frames += panel.frames;
		let remaining = 1500 - (zephyr::uptime_ms() - start);
		if remaining > 0 {
			zephyr::sleep_ms(remaining);
		}
		d.status.logo_ms += (zephyr::uptime_ms() - start) as u32;
		watchdog.kick();
		// Diagnostic images keep their normal home screen and USB controls.
		if unsafe { ferrari_pen_boot() } != 0 {
			zephyr::display_give();
			unsafe {
				ferrari_pen_start();
			}
			return;
		}
		let _ = d.show(Page::Home);
	}
	zephyr::display_give();
}

/// # Safety
/// Caller holds the display lock and provides a writable Status.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_ui(command: u32, out: *mut Status) -> i32 {
	// SAFETY: both pointers are exclusive for the duration of this call.
	let d = unsafe { &mut *DISPLAY.0.get() };
	let result = match command {
		0 => Ok(()),
		2 => d.show(Page::Home),
		3 => d.show(Page::Notes),
		4 => d.show(Page::Grid),
		7 => d.show(Page::Reader),
		8 => d.show(Page::Day),
		9 => d.show(Page::Wireless),
		10 => d.show(Page::Book),
		5 => {
			d.refresh.valid = false;
			if d.slot.is_none()
				&& zephyr::shell_image()
				&& let Err(e) = d.init()
			{
				d.status.error = e;
			}
			d.show(Page::Home)
		}
		6 => {
			d.refresh.valid = false;
			d.status.page = 0;
			Ok(())
		}
		_ => Err(-22),
	};
	unsafe { out.write(d.status) };
	result.err().unwrap_or(0)
}

/// # Safety
/// C holds the display lock (or runs a single-threaded boot probe) until
/// the frame is no longer in use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_logo_frame() -> *const u32 {
	let d = unsafe { &mut *DISPLAY.0.get() };
	screens::logo(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT));
	d.refresh.mask(&d.grey).as_ptr()
}

// A single worker owns both the SPI pins and the display lock for the
// whole session. The IRQ reader only ever copies immutable reports.
use crate::ui::ink::{Approach, Ink, NoteView};

const MONO: usize = WIDTH * HEIGHT / 8;
const PLANE: usize = WIDTH * (HEIGHT - 184) / 8;
struct Writing {
	side: screens::Side,
	toolbar: &'static mut [u8; WIDTH * 184],
	ink: Ink,
	draft: &'static mut [u8; MONO + 2 * PLANE],
}
struct Exclusive(UnsafeCell<Writing>);
// SAFETY: same display lock as DISPLAY.
unsafe impl Sync for Exclusive {}
// Separate zero-initialized storage keeps five MiB out of the FIT.
static mut STROKES: crate::ui::ink::StrokeBuffer = [0; 20 * 65536];
static mut PAPER_MASKS: [[u8; MONO]; 2] = [[0; MONO]; 2];
static mut SHEET: [u8; MONO + 2 * PLANE] = [0; MONO + 2 * PLANE];
static mut TOOLBAR: [u8; WIDTH * 184] = [0; WIDTH * 184];
static WRITING: Exclusive = Exclusive(UnsafeCell::new(Writing {
	side: screens::Side::new(),
	// SAFETY: all four buffers are exclusively borrowed by WRITING.
	toolbar: unsafe { &mut *core::ptr::addr_of_mut!(TOOLBAR) },
	// SAFETY: this is the only reference to STROKES for its entire life.
	// Access to Writing is serialized by the display lock.
	ink: Ink::new(unsafe { &mut *core::ptr::addr_of_mut!(STROKES) }, unsafe {
		&mut *core::ptr::addr_of_mut!(PAPER_MASKS)
	}),
	draft: unsafe { &mut *core::ptr::addr_of_mut!(SHEET) },
}));

#[repr(C)]
struct Report {
	seq: u32,
	cycles: u32,
	data: [u8; 42],
}

unsafe extern "C" {
	fn radio_snapshot(out: *mut Radio);
	fn pdf_begin(dst: *mut u8, base: *mut u8) -> i32;
	fn pdf_changed(dst: *const u8) -> i32;
	fn pdf_finish(dst: *const u8) -> i32;
	fn touch_opened();
	fn touch_angle(enabled: i32) -> i32;
	fn ferrari_stopped() -> i32;
	fn touch_light(level: i32) -> i32;
	fn touch_rotate(image: *mut u8, dir: i32);
	fn touch_orientation(dir: i32);
	fn radio_flight() -> i32;
	fn radio_request(cmd: i32) -> i32;
	fn radio_touch();
	fn notes_paper(slot: u32, value: i32) -> i32;
	fn notes_camera(out: *mut NoteView) -> i32;
	fn notes_move(
		slot: u32,
		dst: *mut u8,
		view: *mut NoteView,
		fx: i32,
		fy: i32,
		tx: i32,
		ty: i32,
		ratio: i32,
	) -> i32;
	fn cloud_history(mode: i32);
	fn notes_open(slot: u32, dst: *mut u8) -> i32;
	fn notes_queue(slot: u32, src: *const u8, flush: bool) -> i32;
	fn draft_copy(pixels: *mut u8, len: usize, save: bool);
	fn ferrari_pen_ready(steps: u32);
	fn ferrari_pen_boot() -> i32;
	fn ferrari_pen_wait(timeout_ms: i32);
	fn ferrari_pen_started(hover: i32, elapsed_ms: u32);
	fn ferrari_pen_collect(pixels: u32);
	fn ferrari_pen_start() -> i32;
	fn ferrari_pen_poll(out: *mut Report) -> i32;
	fn ferrari_pen_charge() -> i32;
	fn ferrari_pen_tool(tool: u32);
	fn ferrari_pen_held(events: u32, age: u32, pressure: u32);
	fn ferrari_pen_signal(
		flags: u32,
		tx1: u32,
		tx2: u32,
		x: i32,
		y: i32,
		at: u32,
		early: u32,
		rejected: u32,
	);
	fn ferrari_pen_received(contact: i32, pressure: u32, cycles: u32, x: i32, y: i32, erase: i32);
	fn ferrari_pen_prepare(frame: *const u32);
	fn ferrari_pen_submit(frame: *const u32, overflow: u32) -> i32;
}

impl Writing {
	fn pack_sheet(&mut self, grey: &[u8]) {
		for (i, g) in grey.as_chunks::<8>().0.iter().enumerate() {
			let mut bits = 0u32;
			for (bit, &v) in g.iter().enumerate() {
				let p = self
					.ink
					.paper
					.logical(i * 8 + bit, crate::ui::waveform::pigment(v)) as u32;
				bits |= ((p & 1) | ((p & 2) << 7) | ((p & 4) << 14)) << bit;
			}
			self.draft[i] = bits as u8;
			if i >= MONO - PLANE {
				self.draft[i + PLANE] = (bits >> 8) as u8;
				self.draft[i + 2 * PLANE] = (bits >> 16) as u8;
			}
		}
	}
	fn restore_sheet(&mut self, grey: &mut [u8], start: usize) {
		for (i, g) in grey
			.as_chunks_mut::<8>()
			.0
			.iter_mut()
			.enumerate()
			.skip(start / 8)
		{
			let low = self.draft[i];
			let (mid, high) = if i >= MONO - PLANE {
				(self.draft[i + PLANE], self.draft[i + 2 * PLANE])
			} else {
				(0, 0)
			};
			for (bit, v) in g.iter_mut().enumerate() {
				let id =
					((low >> bit) & 1) | (((mid >> bit) & 1) << 1) | (((high >> bit) & 1) << 2);
				*v = crate::ui::waveform::tag(id);
			}
		}
		self.ink.paper.compose(grey);
	}
	// The legacy exchange format has one bit per pixel. Flatten only
	// after the full local save, never in the working canvas.
	fn flatten_exchange(&mut self) {
		for i in MONO - PLANE..MONO {
			self.draft[i] |= self.draft[i + PLANE] | self.draft[i + 2 * PLANE];
		}
	}
	// Same DMA frames and pen waveform as Note, without touching its recording,
	// template, PDF or draft state. Drain every pulse before returning to UI.
	fn practice_stroke(&mut self, d:&mut Display, mut point:crate::ui::ink::Point, down:&mut bool, finger:&mut Touch)->Result<bool,i32>{
		let mut panel=Driver{started:None,frames:0};
		let dir=d.quick.dir;
		self.ink.reset(&mut d.grey);
		for f in &mut d.refresh.frames {
			f.0.fill(0);
			unsafe { ferrari_pen_prepare(f.0.as_ptr()); }
		}
		d.practice.lift();
		let mut next=0;
		let mut running=true;
		let mut first=true;
		let mut last=zephyr::uptime_ms();
		panel.begin()?;
		d.refresh.valid=false;
		loop {
			if *down && running {
				if self.ink.busy(){unsafe{ferrari_pen_collect(self.ink.pending() as u32)}}
				else if !first{unsafe{ferrari_pen_wait(12)}}
				for _ in 0..32 {
					if !first {
						let mut r=Report{seq:0,cycles:0,data:[0;42]};
						match unsafe{ferrari_pen_poll(&mut r)} {
							0=>break,
							1=>{},
							_=>{running=false;break;}
						}
						let Some(p)=crate::ui::ink::decode(&r.data) else{continue};
						point=p;
						last=zephyr::uptime_ms();
						crate::power::activity(last);
						finger.marker(r.cycles);
					}
					first=false;
					*down=point.contact;
					if !*down {break;}
					let (x,y)=touch::rotate(point.x,point.y,dir);
					d.practice.sample(point,x,y,dir,|i,black|self.ink.pixel(&mut d.grey,i,black));
				}
			}
			if !self.ink.busy(){
				if !running || !*down || zephyr::uptime_ms()-last>120 {break;}
				continue;
			}
			let frame=&mut d.refresh.frames[next].0;
			self.ink.tick(&mut d.grey,&d.refresh.profile,frame);
			if unsafe{ferrari_pen_submit(frame.as_ptr(),self.ink.overflow)}!=0{
				let _=panel.end();
				return Err(-501);
			}
			next^=1;
		}
		panel.end()?;
		d.refresh.adopt_settled_ink(&d.grey);
		Ok(running)
	}
	fn run(&mut self, d: &mut Display) -> Result<(), i32> {
		if d.slot.is_none() {
			if !zephyr::shell_image() {
				return Err(-11);
			}
			d.init()?;
		}
		unsafe {
			ferrari_pen_ready(d.refresh.profile.pen.len() as u32);
		}
		crate::power::activity(zephyr::uptime_ms());
		crate::ui::content::load();
		d.shell.load();
		d.shell.restore_package();
		#[cfg(feature="ui-audit")]
		self.audit(d)?;
		let mut page = settings::start();
		let mut pending_setup = true;
		let mut seen_key=0;
		let mut key_guard=0;
		let mut finger = Touch::default();
		let mut candidate = 4;
		let mut sample = 0;
		let mut down = false;
		loop {
			let mut live = d.live();
			if pending_setup && live.radio.storage != 0 {
				pending_setup = false;
				d.setup = Wizard::load();
				if d.setup.active() {
					page = Page::Settings;
					d.settings = SettingsPanel::Index;
				}
			}
			d.paint(page, live)?;
			let mut last = zephyr::uptime_ms();
			loop {
				if SPACES.contains(&page) && !d.quick.shown && d.browser.ready_to_write() {
					if !self.write(d, page, &mut down)? {
						return Ok(());
					}
					finger = Touch::default();
					break;
				}
				let reason = d.sleep_request();
				if reason != 0 {
					d.sleep(reason)?;
					finger = Touch::default();
					down = false;
					continue;
				}
				finger.seeking = d.browser.overlay == Overlay::Browse;
				unsafe {
					ferrari_pen_wait(if mirror_watching()!=0 { 80 } else if d.quick.locked { 1000 } else { 250 });
				}
				let mut action = Action::None;
				let mut typed = false;
				if !down && finger.idle() && crate::ui::content::poll() {
					// Never let a tap queued for the old preview approve a new one.
					if d.shell.choosing_package() {
						d.shell.close_packages();
					}
					break;
				}
				for _ in 0..128 {
					let mut r = Report {
						seq: 0,
						cycles: 0,
						data: [0; 42],
					};
					let polled=unsafe { ferrari_pen_poll(&mut r) };
                    match polled {
						1 => {
							crate::power::activity(zephyr::uptime_ms());
						}
						0 if !down && unsafe{mirror_pending()!=0} => {},
                        0 => break,
						_ => {
							d.picker.clear();
							return Ok(());
						}
					}
					let event = if polled==0 {
                        let private=d.setup.active() || d.quick.shown || page==Page::Wireless ||
                            (page==Page::Settings && matches!(d.settings,SettingsPanel::Cloud(_)|SettingsPanel::Access|SettingsPanel::EditAccess(_)|SettingsPanel::Choose(settings::ACCESS)));
                        let Some(event)=remote(&d.grey,private) else {break};
                        Some(event)
                    } else if r.data[0] == 0x62 {
						{
                        finger.widget_edit = d.shell.moving_widgets();
                        let result=finger.read_panel(&r.data, r.cycles, r.seq, d.quick.dir, &d.quick);
                        if let Some((from,to))=finger.widget_drop.take(){
                            if let (Some(a),Some(b))=(View::Widgets.point(from.0,from.1),View::Widgets.point(to.0,to.1)){
                                d.shell.move_widget(a,b);
                                typed=true;
                                break;
                            }
                        }
                        result
                        }
					} else if let Some(p) = crate::ui::ink::decode(&r.data) {
						if p.in_range {
							finger.marker(r.cycles);
						}
						let pressed = !down && p.contact && !p.erase;
						down = p.contact;
						let (x, y) = touch::rotate(p.x, p.y, d.quick.dir);
						if d.setup.practicing() && !d.quick.shown && p.contact && setup::Pad::contains(x,y) {
							if !self.practice_stroke(d,p,&mut down,&mut finger)? {return Ok(())}
							break;
						}
						pressed.then_some(Gesture::Tap(x, y))
					} else {
						None
					};
					if let Some(e) = event && !d.quick.shown && !matches!(e,Gesture::Pull(..)) {
						if d.setup.active() {
							if !d.setup.nested {
								let effect=d.setup.handle(e);
								if !d.setup.practicing(){d.practice.clear();}
								match effect {
									Effect::Paint => {},
									Effect::Wifi => { d.picker.open(1); page=Page::Wireless; d.setup.nested=true; },
									Effect::Form(panel) => {d.settings=panel;d.setup.nested=true;},
									Effect::Web => {d.setup.message=if touch::web(1,&mut [0;64])<0 {"Web unavailable"} else {""};},
									Effect::Light(n) => {if unsafe{touch_light(n)}==0 { d.quick.level=n; d.setup.message=""; }else{ d.setup.message="Light unavailable"; }},
									Effect::Finish(manual) => {
										d.settings=SettingsPanel::Index;
										if !manual {page=settings::start();}
									}
								}
								typed=true;
								break;
							}
							if !d.shell.modal() && matches!(e,Gesture::Tap(x,y) if (550..1070).contains(&x)&&(74..180).contains(&y))
								|| (page==Page::Wireless && !d.picker.nested() && matches!(e,Gesture::Tap(x,y) if x<540&&(180..330).contains(&y))) {
								d.picker.clear();
								d.settings=SettingsPanel::Index;
								d.setup.nested=false;
								page=Page::Settings;
								typed=true;
								break;
							}
						} else if page==Page::Settings && d.settings==SettingsPanel::Index && !d.shell.modal()
							&& matches!(e,Gesture::Tap(x,y) if setup::launch(x,y)) {
							pending_setup=false;
							d.setup=Wizard::load();
							d.setup.start();
							typed=true;
							break;
						}
					}
					let Some(event) = event.and_then(|e| d.layout_event(page, e)) else {
						continue;
					};
					if zephyr::uptime_ms()<key_guard {continue;}
					if d.browser.overlay != Overlay::None {
						if let Gesture::Preview(x) = event
							&& d.browser.overlay == Overlay::Browse
						{
							if !d.browser.preview_page(x) {
								continue;
							}
						} else if let Some(target) = d.browser.overlay_event(event) {
							d.browser.navigate(target, false);
						}
						typed = true;
						break;
					}
					if (d.shell.modal() || d.browser.menu_open())
						&& !d.quick.shown && !matches!(event, Gesture::Tap(_, _))
					{
						continue;
					}
					if d.quick.shown || matches!(event, Gesture::Pull(..)) {
						d.control(event, live);
						typed = true;
						break;
					}
					if !d.setup.active() && event == Gesture::Right
						&& finger.from_left()
						&& d.shell.open_rail(page, &d.browser)
					{
						typed = true;
						break;
					}
					if !d.setup.active() && let Some(cmd) = d.shell.package_event(page, &d.browser, event) {
						if cmd == Action::None {
							continue;
						}
						action = cmd;
						break;
					}
					let (x, y) = match event {
						Gesture::Tap(x, y) if (0..1620).contains(&x) => (x, y),
						e if SPACES.contains(&page) => {
							if d.browser.showing() || e == Gesture::Drawer {
								if let Some(target) = d.browser.reader_gesture(e) {
									d.browser.navigate(target, false);
								}
							} else if page == Page::Home {
								d.browser.list_gesture(e);
							} else if page == Page::Reader
								&& matches!(
									e,
									Gesture::Left | Gesture::Right | Gesture::Up | Gesture::Down
								) {
								let _ = crate::ui::library::tap(
									page,
									if matches!(e, Gesture::Left | Gesture::Up) {
										1350
									} else {
										180
									},
									1630,
								);
							}
							typed = true;
							break;
						}
						_ => continue,
					};
					let tap = if d.setup.browsing() && page==Page::Settings && d.settings==SettingsPanel::Index && !d.shell.modal() && y<330 {
						if x<520&&y>=160{d.setup.nested=false;typed=true;break;}
						continue;
					}else if d.setup.active() && !(d.setup.browsing() && page==Page::Settings && d.settings==SettingsPanel::Index){Action::Select(x,y)} else if page == Page::Wireless
						&& d.picker.nested()
						&& y < 330 && !d.shell.modal()
					{
						Action::Select(x, y)
					} else {
						d.shell.tap(
							page,
							x,
							y,
							&mut d.browser,
							&mut d.settings,
							zephyr::uptime_ms(),
						)
					};
					// Consume each buffered key edge in order. Only batch the paint.
					if let Action::Select(x, y) = tap
						&& page == Page::Wireless
						&& d.picker.typing()
						&& (924..1650).contains(&y)
					{
						unsafe {
							radio_touch();
						}
						d.picker.input(x, y, live.radio);
						typed = true;
					} else if tap != Action::None {
						action = tap;
						break;
					}
				}
				match action {
					Action::RadioTab(mode) => {
						d.browser.dismiss();
						d.shell.enter(page, Page::Wireless);
						d.picker.open(mode);
						page = Page::Wireless;
						break;
					}
					Action::Show(next) if next == page => {
						typed = true;
					}
					Action::Show(next) => {
						d.browser.dismiss();
						d.shell.enter(page, next);
						d.picker.clear();
						if next == Page::Settings {
							d.settings = SettingsPanel::Index;
						}
						if next == Page::Wireless {
							d.picker.open(1);
						}
						page = next;
						break;
					}
					Action::Write => {
						if !self.write(d, page, &mut down)? {
							return Ok(());
						}
						if d.browser.showing() && !SPACES.contains(&page) {
							page = Page::Home;
						}
						finger = Touch::default();
						break;
					}
					Action::Select(x, y) => {
						unsafe {
							radio_touch();
						}
						if SPACES.contains(&page) {
							if d.browser.showing() {
								d.browser.view_tap(x, y);
							} else if let Some(i) = if page == Page::Home {
								d.browser.shelf_tap(x, y, &mut d.shell)
							} else {
								d.browser.reading_tap(x, y)
							} {
								d.shell.origin = page;
								d.settings = SettingsPanel::Cloud(crate::ui::cloud::Form::at(i));
								page = Page::Settings;
								break;
							}
						} else if page == Page::Settings {
							match d.settings.tap(x, y, live) {
								Event::Network(mode) => {
									d.picker.open(mode);
									page = Page::Wireless;
									break;
								}
								Event::Command(cmd) => unsafe {
									radio_request(cmd);
								},
								Event::Paint => {}
							}
							if d.settings==SettingsPanel::Index && !d.setup.browsing(){d.setup.nested=false;}
						} else if let Some(cmd) = d.picker.input(x, y, live.radio) {
							if cmd == -1 {
								if !d.setup.browsing(){d.setup.nested=false;}
								d.picker.clear();
								d.settings = SettingsPanel::Index;
								page = Page::Settings;
								break;
							}
							unsafe {
								radio_request(cmd);
							}
						}
						live = d.live();
						d.paint(page, live)?;
						last = zephyr::uptime_ms();
					}
					_ => {}
				}
				let now = d.live();
				let time = zephyr::uptime_ms();
				if !down && finger.idle() && !d.quick.shown && !d.shell.modal() && !d.browser.showing()
					&& ((!d.setup.active() && page==Page::Dashboard) || (page==Page::Settings && matches!(d.settings,SettingsPanel::Access|SettingsPanel::Index) && (!d.setup.active()||d.setup.nested)))
					&& let Some(edit)=crate::ui::access::prompt(&mut seen_key) {
					if page!=Page::Settings { d.shell.enter(page,Page::Settings);page=Page::Settings; }
					d.settings=edit;
					key_guard=time+900;
					break;
				}
				if !d.quick.locked && !down && finger.idle() && time - sample >= 230 {
					sample = time;
					let dir = unsafe { touch_angle(1) };
					if (0..4).contains(&dir) && dir == candidate && dir != d.quick.dir {
						d.quick.dir = dir;
						unsafe {
							touch_orientation(dir);
						}
						d.paint(page, now)?;
						live = now;
						last = time;
					}
					candidate = dir;
				}
				if pending_setup && now.radio.storage!=0 && !d.quick.shown && !d.shell.modal() && !d.browser.showing() {break;}
				let nav = match if d.setup.active() || d.shell.modal()
					|| d.browser.menu_open()
					|| d.browser.showing()
					|| d.quick.shown
					|| d.browser.overlay != Overlay::None
				{
					0
				} else {
					now.radio.key
				} {
					0x3a | 0x29 => Some(Page::Dashboard),
					0x3b => Some(Page::Home),
					0x3c => Some(Page::Day),
					0x3d => Some(Page::Apps),
					key @ (0x4f | 0x50) => SPACES
						.iter()
						.position(|v| *v == page)
						.map(|p| SPACES[(p + if key == 0x4f { 1 } else { 3 }) % 4]),
					_ => None,
				};
				if let Some(next) = nav {
					d.browser.dismiss();
					d.shell.enter(page, next);
					d.picker.clear();
					page = next;
					break;
				}
				if (page == Page::Apps && !d.quick.shown && d.shell.tick(time))
					|| (typed && matches!(action, Action::None | Action::Show(_)))
					|| now.utc / 60 != live.utc / 60
					|| now.pen != live.pen
					|| now.radio != live.radio
					|| zephyr::uptime_ms() - last >= 60000
				{
					d.paint(page, now)?;
					live = now;
					last = zephyr::uptime_ms();
				}
			}
		}
	}
	// Keep the writing engine and undo history intact while the panel is modal.
	fn note_menu(
		&mut self,
		d: &mut Display,
		finger: &mut Touch,
		held: &mut bool,
		target: &mut Option<Target>,
		choice: &mut Choice,
		dirty: bool,
		paper: bool,
	) -> Result<bool, i32> {
		let mut picker = crate::ui::paper::Picker::new(paper, self.ink.paper.id);
		self.toolbar.copy_from_slice(&d.grey[..WIDTH * 184]);
		self.pack_sheet(&d.grey);
		let mut live = d.live();

		let mut down = *held;
		let mut running = true;
		loop {
			self.restore_sheet(&mut d.grey, 0);
			d.grey[..WIDTH * 184].copy_from_slice(self.toolbar);
			if self.ink.side {
				self.side.draw(self.ink.erasing);
				apply(
					&mut Canvas::new(&mut self.side.0, screens::SIDE_W, screens::SIDE_H),
					View::Toolbar,
				);
				self.side.swap(&mut d.grey);
			}
			if picker.open {
				picker.draw(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT));
			} else if d.browser.overlay == Overlay::Tools {
				d.shell.tools(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT))
			} else if d.browser.overlay != Overlay::None {
				d.browser
					.render_overlay(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT));
			} else if d.quick.shown {
				capture(&mut d.quick, &d.grey, false, false);
				d.quick
					.draw(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT), live, unsafe {
						radio_flight()
					});
			}
			let layer = if picker.open {
				Some(View::Templates)
			} else {
				d.browser.overlay.layout()
			};
			if let Some(v) = layer {
				apply(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT), v)
			} else if d.quick.shown {
				project(
					&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT),
					View::Quick,
					d.quick.layout_offset(),
				)
			}
			d.refresh.present(
				&d.grey,
				&mut Driver {
					started: None,
					frames: 0,
				},
			)?;
			if !picker.open && !d.quick.shown && d.browser.overlay == Overlay::None {
				if self.ink.side {
					self.side.swap(&mut d.grey);
				}
				break;
			}
			loop {
				let reason = d.sleep_request();
				if reason != 0 {
					// The modal editor may hold an uncommitted sheet.
					if reason == crate::power::SWITCH { continue; }
					d.sleep(reason)?;
					*finger = Touch::default();
					finger.note_history = !d.browser.showing();
					down = false;
					continue;
				}
				unsafe {
					ferrari_pen_wait(if mirror_watching()!=0{80}else{350});
				}
				let mut r = Report {
					seq: 0,
					cycles: 0,
					data: [0; 42],
				};
				let polled=unsafe { ferrari_pen_poll(&mut r) };
                match polled {
					0 if !down && unsafe{mirror_pending()!=0}=>{},
                    0 => {
						let now = d.live();
						if live.radio != now.radio {
							live = now;
							break;
						}
						continue;
					}
					1 => {
						crate::power::activity(zephyr::uptime_ms());
					}
					_ => {
						d.quick.shown = false;
						d.browser.overlay = Overlay::None;
						picker.open = false;
						running = false;
						break;
					}
				}
				let e = if polled==0 {remote(&d.grey,d.quick.shown)}else if r.data[0] == 0x62 {
					finger.seeking = d.browser.overlay == Overlay::Browse;
					finger.read_panel(&r.data, r.cycles, r.seq, 0, &d.quick)
				} else if let Some(p) = crate::ui::ink::decode(&r.data) {
					if p.in_range {
						finger.marker(r.cycles);
					}
					let pressed = !down && p.contact && !p.erase;
					down = p.contact;
					pressed.then_some(Gesture::Tap(p.x, p.y))
				} else {
					None
				};
				if let Some(event) = e.and_then(|e| {
					if let Some(v) = layer {
						v.event(e)
					} else {
						Some(e)
					}
				}) {
					if picker.open {
						if let Gesture::Tap(x, y) = event
							&& let Some(id) = picker.tap(x, y)
						{
							if unsafe { notes_paper(d.shell.draft_slot, id as i32) } == 0 {
								self.ink.paper.prepare(id, self.ink.view);
								picker.open = false;
							} else {
								picker.failed = true
							}
						}
						break;
					}
					if d.quick.shown {
						d.control(event, live);
					} else if d.browser.overlay == Overlay::Tools {
						if let Gesture::Tap(x, y) = event {
							if Shell::tool_swap(x, y) {
								self.ink.erasing = false;
								settings::switch_tool()
							} else if let Some((key, n)) = d.shell.tool_at(x, y) {
								self.ink.erasing = false;
								settings::temporary(key, n)
							} else if Shell::tool_dismiss(x, y) {
								d.browser.overlay = Overlay::None
							}
						}
					} else if d.browser.overlay == Overlay::Confirm {
						if let Gesture::Tap(x, y) = event
							&& let Some(v) = navigation::choice(x, y)
						{
							*choice = v;
							if v == Choice::Cancel {
								*target = None;
							}
							d.browser.overlay = Overlay::None;
						}
					} else if let Some(next) = d.browser.overlay_event(event) {
						*target = Some(next);
						if dirty {
							d.browser.overlay = Overlay::Confirm;
						}
					}
					break;
				}
			}
		}
		for f in &mut d.refresh.frames {
			f.0.fill(0);
			unsafe {
				ferrari_pen_prepare(f.0.as_ptr());
			}
		}
		crate::ui::ink::Ink::restore_pixels(&mut d.grey);
		finger.seeking = false;
		*held = down;
		Ok(running)
	}
	fn write(&mut self, d: &mut Display, _return_page: Page, down: &mut bool) -> Result<bool, i32> {
		let result = self.write_sheet(d, _return_page, down);
		if matches!(result, Ok(true)) && !self.ink.pdf {
			d.refresh.leave_note();
		}
		result
	}
	fn write_sheet(
		&mut self,
		d: &mut Display,
		_return_page: Page,
		down: &mut bool,
	) -> Result<bool, i32> {
		let _sheet = settings::Sheet;
		let pdf = d.browser.showing() && SPACES.contains(&_return_page);
		self.ink.pdf = pdf;
		self.ink.view = NoteView::ORIGIN;
		self.ink.paper.prepare(0, self.ink.view);
		let mut due = None::<i64>;
		let mut queued = false;
		self.ink.side = true;
		self.ink.erasing = false;
		screens::writing_header(
			&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT),
			d.shell.draft_slot,
			pdf,
		);
		let mut move_to_library = false;
		if !pdf {
			let mut c = Canvas::new(&mut d.grey, WIDTH, HEIGHT);
			crate::ui::screens::note_action(&mut c, d.shell.local_note());
		}
		if pdf {
			let mut c = Canvas::new(&mut d.grey, WIDTH, HEIGHT);

			desk::label(&mut c, 100, 2075, "Local PDF notes");
			if unsafe { pdf_begin(d.grey.as_mut_ptr(), self.ink.base.as_mut_ptr()) } != 0 {
				return Ok(true);
			}
			if d.browser.zoom.scale != 100 {
				d.browser
					.zoom
					.project(&mut d.grey, Some(&mut self.ink.base));
				d.browser
					.zoom
					.draw(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT), 2008);
			}
		} else {
			self.draft.fill(0);
			if unsafe { notes_open(d.shell.draft_slot, self.draft.as_mut_ptr()) } != 0 {
				d.shell.draft_error();
				return Ok(true);
			}
			let paper = unsafe { notes_paper(d.shell.draft_slot, -1) };
			if paper < 0 {
				d.shell.draft_error();
				return Ok(true);
			}
			if paper == 0 && self.draft.iter().all(|&b| b == 0) {
				unsafe {
					draft_copy(self.draft.as_mut_ptr(), MONO, false);
				}
				if self.draft.iter().any(|&b| b != 0) {
					// Imported PBM has no editable source strokes.
					unsafe { cloud_history(4) };
					due = Some(zephyr::uptime_ms() + 900);
				}
			}
			unsafe {
				notes_camera(&mut self.ink.view);
				self.ink.paper.prepare(paper as u8, self.ink.view);
			}
			screens::canvas_scale(
				&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT),
				self.ink.view.step,
			);
			d.shell.remember_draft();
			self.restore_sheet(&mut d.grey, 184 * WIDTH);
		}
		let mut live_bar = d.live();
		let mut battery = zephyr::Battery::read().map(|b| b.charge_percent);
		crate::ui::status::draw(
			&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT),
			live_bar,
			battery,
		);
		let header = writing_view(pdf, d.shell.local_note(), false);
		apply(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT), header);
		apply(&mut Canvas::new(&mut d.grey, WIDTH, HEIGHT), View::Status);
		let mut check_bar = zephyr::uptime_ms() + 1000;
		let mut check_battery = check_bar + 59000;
		d.status.page = 0;
		let mut panel = Driver {
			started: None,
			frames: 0,
		};
		let document = if pdf { d.browser.rendered_page() } else { None };
		self.side.draw(self.ink.erasing);
		apply(
			&mut Canvas::new(&mut self.side.0, screens::SIDE_W, screens::SIDE_H),
			View::Toolbar,
		);
		self.side.swap(&mut d.grey);
		d.refresh.present_page(
			&d.grey,
			&mut panel,
			settings::get(settings::REFRESH) == 1
				&& document.is_some()
				&& document != d.presented_document,
		)?;
		self.side.swap(&mut d.grey);
		d.presented_document = document;
		self.ink.reset(&mut d.grey);
		for f in &mut d.refresh.frames {
			f.0.fill(0);
			unsafe {
				ferrari_pen_prepare(f.0.as_ptr());
			}
		}
		let mut save_failed = false;
		let mut pending = None;
		let mut destination = None;
		let mut discard = false;
		let mut home = false;
		let mut next = 0;
		let mut scanning = false;
		let mut ink_changed = false;
		let mut previous = 0u32;

		let mut finger = Touch::default();
		finger.note_history = !pdf;
		// The press that opened Note still owns the pen until lift, even
		// when more contact packets arrived during the page transition.
		let mut held = *down;

		let mut stop = false;
		let mut approach = Approach::default();
		loop {
			if !self.ink.busy() {
				let left = approach.remaining(zephyr::uptime_ms());
				if scanning && (stop || pending.is_some() || left == 0) {
					panel.end()?;
					scanning = false;
				}
				if !scanning && !stop && pending.is_none() {
					let reason = d.sleep_request();
					if reason != 0 {
						if reason == crate::power::SWITCH && (held || save_failed ||
							(pdf && unsafe { pdf_changed(d.grey.as_ptr()) } != 0)) { continue; }
						self.ink.lift();
						if !pdf && (due.is_some() || queued) {
							self.pack_sheet(&d.grey);
							let rc = unsafe {
								notes_queue(d.shell.draft_slot, self.draft.as_ptr(), true)
							};
							if rc == 0 {
								due = None;
								queued = false;
							} else if reason == crate::power::SWITCH { continue; }
						}
						if self.ink.side {
							self.side.swap(&mut d.grey);
						}
						d.refresh.adopt_settled_ink(&d.grey);
						d.sleep(reason)?;
						if self.ink.side {
							self.side.swap(&mut d.grey);
						}
						for frame in &mut d.refresh.frames {
							frame.0.fill(0);
							unsafe {
								ferrari_pen_prepare(frame.0.as_ptr());
							}
						}
						finger = Touch::default();
						finger.note_history = !pdf;
						held = false;
						previous = 0;
						ink_changed = false;
						continue;
					}
				}
				// Rebuild the baseline only at a UI boundary. No full-canvas
				// work during hover, writing or ordinary pen-up pauses.
				if ink_changed && (pending.is_some() || stop) {
					debug_assert!(!scanning);
					if self.ink.side {
						self.side.swap(&mut d.grey);
					}
					d.refresh.adopt_settled_ink(&d.grey);
					if self.ink.side {
						self.side.swap(&mut d.grey);
					}
					ink_changed = false;
				}
				if !pdf
					&& !stop && !scanning
					&& (pending.is_some() || due.is_some_and(|t| t <= zephyr::uptime_ms()))
					&& due.is_some()
				{
					self.pack_sheet(&d.grey);
					if unsafe { notes_queue(d.shell.draft_slot, self.draft.as_ptr(), false) } == 0 {
						due = None;
						queued = true;
					} else {
						due = Some(zephyr::uptime_ms() + 250);
					}
				}
				if let Some(event) = pending.take() {
					self.ink.lift();
					if !pdf
						&& matches!(
							event,
							Gesture::Transform { .. }
								| Gesture::Undo | Gesture::Redo
								| Gesture::Tap(..)
						) {
						let (mut view, fx, fy, tx, ty, ratio) = match event {
							Gesture::Transform {
								from: (x, y),
								to: (a, b),
								ratio,
							} => (self.ink.view, x, y, a, b, ratio),
							Gesture::Undo | Gesture::Redo => {
								(self.ink.history_view(event == Gesture::Redo), 0, 0, 0, 0, 0)
							}
							_ => (NoteView::ORIGIN, 0, 0, 0, 0, 0),
						};
						if ratio != 0 || view != self.ink.view {
							// Do not replace the live page until its last snapshot is durable.
							let mut rc = 0;
							if queued || due.is_some() {
								let src = if due.is_some() {
									self.pack_sheet(&d.grey);
									self.draft.as_ptr()
								} else {
									core::ptr::null()
								};
								rc = unsafe { notes_queue(d.shell.draft_slot, src, true) };
							}
							if rc == 0 {
								rc = unsafe {
									notes_move(
										d.shell.draft_slot,
										self.draft.as_mut_ptr(),
										&mut view,
										fx,
										fy,
										tx,
										ty,
										ratio,
									)
								};
							}
							if rc != 0 {
								save_failed = true;
								queued = false;
								due = None;
								let mut bar = Canvas::new(self.toolbar, WIDTH, 184);
								bar.clear();
								desk::body(&mut bar, 60, 106, "Retry");
								desk::label(
									&mut bar,
									320,
									105,
									if rc == -28 {
										"Draft storage full"
									} else {
										"Canvas unavailable"
									},
								);
								desk::label(&mut bar, 1260, 105, "Discard");
								apply(&mut bar, View::RetryNote);
								for (i, &v) in self
									.toolbar
									.iter()
									.enumerate()
									.skip(WIDTH * crate::ui::status::HEIGHT)
								{
									self.ink.pixel(&mut d.grey, i, v >= 128);
								}
								continue;
							}
							queued = false;
							due = None;
							self.ink.view = view;
							self.ink.paper.prepare(self.ink.paper.id, view);
							self.restore_sheet(&mut d.grey, 184 * WIDTH);
							let mut bar = Canvas::new(self.toolbar, WIDTH, 184);
							screens::writing_header(&mut bar, d.shell.draft_slot, false);
							screens::note_action(&mut bar, d.shell.local_note());
							screens::canvas_scale(&mut bar, view.step);
							apply(&mut bar, header);
							d.grey[60 * WIDTH..184 * WIDTH]
								.copy_from_slice(&self.toolbar[60 * WIDTH..]);
							if self.ink.side {
								self.side.swap(&mut d.grey);
							}
							d.refresh.present(&d.grey, &mut panel)?;
							if self.ink.side {
								self.side.swap(&mut d.grey);
							}
							Ink::restore_pixels(&mut d.grey);
							for f in &mut d.refresh.frames {
								f.0.fill(0);
								unsafe {
									ferrari_pen_prepare(f.0.as_ptr());
								}
							}
						}
						if matches!(event, Gesture::Undo | Gesture::Redo) {
							if event == Gesture::Undo {
								self.ink.undo(&mut d.grey)
							} else {
								self.ink.redo(&mut d.grey)
							}
							due = Some(zephyr::uptime_ms() + 900);
						}
						previous = 0;
						approach = Approach::default();
						next = 0;
						continue;
					}
					let before = d.browser.zoom;
					let mut target = match event {
						Gesture::Pull(..) => {
							d.control(event, d.live());
							None
						}
						Gesture::Paper | Gesture::RefreshBar => None,
						Gesture::ToggleSide => {
							self.ink.side = !self.ink.side;
							self.ink.erasing = false;
							None
						}
						Gesture::Tools => {
							d.browser.overlay = Overlay::Tools;
							None
						}
						Gesture::Close => Some(Target::Exit),
						Gesture::Tap(0..=319, 0..=169) if pdf => Some(Target::Reader),
						Gesture::Tap(_, _) => {
							d.browser.zoom = Zoom::FIT;
							None
						}
						_ => d.browser.gesture(event),
					};
					if before != d.browser.zoom && pdf {
						d.browser
							.zoom
							.project(&mut d.grey, Some(&mut self.ink.base));
						let mut c = Canvas::new(&mut d.grey, WIDTH, HEIGHT);
						for row in c.pixels.chunks_exact_mut(WIDTH).skip(1990) {
							row[665..955].fill(0);
						}
						if d.browser.zoom.scale > 100 {
							d.browser.zoom.draw(&mut c, 2008);
						}
						if self.ink.side {
							self.side.swap(&mut d.grey);
						}
						d.refresh.present(&d.grey, &mut panel)?;
						if self.ink.side {
							self.side.swap(&mut d.grey);
						}
						self.ink.reset(&mut d.grey);
						for f in &mut d.refresh.frames {
							f.0.fill(0);
							unsafe {
								ferrari_pen_prepare(f.0.as_ptr());
							}
						}
					}
					let mut choice = Choice::Save;
					let dirty = pdf
						&& (target.is_some() || d.browser.overlay != Overlay::None)
						&& unsafe { pdf_changed(d.grey.as_ptr()) } != 0;
					if target.is_some() && dirty {
						d.browser.overlay = Overlay::Confirm;
					}
					if (matches!(
						event,
						Gesture::Paper | Gesture::ToggleSide | Gesture::RefreshBar
					) || d.quick.shown || d.browser.overlay != Overlay::None)
						&& !self.note_menu(
							d,
							&mut finger,
							&mut held,
							&mut target,
							&mut choice,
							dirty,
							event == Gesture::Paper,
						)? {
						stop = true;
						target = None;
					}
					if let Some(t) = target {
						destination = Some(t);
						discard = choice == Choice::Discard;
						home = true;
						stop = true;
						*down = held;
					}
					previous = 0;
					approach = Approach::default();
					next = 0;
					if !stop {
						continue;
					}
				}
				if stop {
					if pdf {
						let rc = unsafe {
							pdf_finish(if discard {
								core::ptr::null()
							} else {
								d.grey.as_ptr()
							})
						};
						if rc == 0 {
							if let Some(t) = destination {
								d.browser.navigate(t, true);
							}
							return Ok(home);
						}
						if !home {
							unsafe {
								pdf_finish(core::ptr::null());
							}
							return Ok(false);
						}
						save_failed = true;

						stop = false;
						home = false;
						let mut toolbar = Canvas::new(self.toolbar, WIDTH, 184);
						toolbar.clear();
						desk::body(&mut toolbar, 60, 106, "Retry");
						desk::label(
							&mut toolbar,
							300,
							105,
							if rc == -28 {
								"Not saved: storage full"
							} else {
								"Not saved: storage error"
							},
						);
						desk::label(&mut toolbar, 1260, 105, "Discard");
						apply(&mut toolbar, View::RetryPdf);
						for (i, &v) in self
							.toolbar
							.iter()
							.enumerate()
							.skip(WIDTH * crate::ui::status::HEIGHT)
						{
							self.ink.pixel(&mut d.grey, i, v >= 128);
						}
						continue;
					}
					self.pack_sheet(&d.grey);
					if due.is_some() || queued {
						let src = if due.is_some() {
							self.draft.as_ptr()
						} else {
							core::ptr::null()
						};
						let rc = unsafe { notes_queue(d.shell.draft_slot, src, true) };
						if rc != 0 {
							save_failed = true;
							stop = false;
							home = false;
							destination = None;
							let mut toolbar = Canvas::new(self.toolbar, WIDTH, 184);
							toolbar.clear();
							desk::body(&mut toolbar, 60, 106, "Retry");
							desk::label(
								&mut toolbar,
								285,
								105,
								if rc == -28 {
									"Draft storage full"
								} else {
									"Draft not saved"
								},
							);
							desk::label(&mut toolbar, 1260, 105, "Discard");
							apply(&mut toolbar, View::RetryNote);
							for (i, &v) in self
								.toolbar
								.iter()
								.enumerate()
								.skip(WIDTH * crate::ui::status::HEIGHT)
							{
								self.ink.pixel(&mut d.grey, i, v >= 128);
							}
							due = None;
							queued = false;
							continue;
						}
					}
					unsafe {
						self.flatten_exchange();
						draft_copy(self.draft.as_mut_ptr(), MONO, true);
					}
					if let Some(t) = destination {
						d.browser.navigate(t, false);
					}
					if move_to_library {
						d.shell.save_to_library();
					} else if d.shell.local_note() {
						d.shell.return_to_local();
					}
					return Ok(home);
				}
				// A blank, idle frame is safe to repeat during approach.
				unsafe {
					ferrari_pen_wait(if scanning {
						left
					} else if mirror_watching()!=0 {80} else if let Some(t) = due {
						(t - zephyr::uptime_ms()).clamp(1, 1000) as i32
					} else {
						1000
					});
				}
			} else if scanning && !stop && pending.is_none() {
				// Pick up points that arrived just after the previous flip.
				unsafe {
					ferrari_pen_collect(self.ink.pending() as u32);
				}
			}
			if !stop && pending.is_none() {
				for _ in 0..32 {
					let mut r = Report {
						seq: 0,
						cycles: 0,
						data: [0; 42],
					};
					let polled=unsafe { ferrari_pen_poll(&mut r) };
                    match polled {
						1 => {
							crate::power::activity(zephyr::uptime_ms());
						}
						0 if !*down && !self.ink.busy() && unsafe{mirror_pending()!=0}=>{},
                        0 => break,
						_ => {
							stop = true;
							break;
						}
					}
					let tap = polled==0 || r.data[0] == 0x62;
					let point = if tap {
						let event=if polled==0{
                            if self.ink.side {self.side.swap(&mut d.grey);}
                            let e=remote(&d.grey,d.quick.shown);
                            if self.ink.side {self.side.swap(&mut d.grey);}
                            if e.is_none(){break}
                            e
                        }else{finger.read(&r.data, r.cycles, r.seq, 0, false)};
                        match event {
							Some(Gesture::Undo | Gesture::Redo)
								if settings::get(settings::HISTORY) != 0 =>
							{
								None
							}
							Some(Gesture::Tap(x, y))
								if y < 170 || (self.ink.side && screens::on_side(x, y)) =>
							{
								held = false;
								Some(crate::ui::ink::Point {
									x,
									y,
									pressure: 0,
									tilt: [0; 2],
									erase: false,
									contact: true,
									in_range: true,
								})
							}
							Some(
								e @ (Gesture::Undo | Gesture::Redo | Gesture::Transform { .. }),
							) if !pdf && !save_failed => {
								pending = Some(e);
								break;
							}
							Some(e @ (Gesture::Undo | Gesture::Redo)) if !save_failed => {
								self.ink.lift();
								if !pdf {
									due = Some(zephyr::uptime_ms() + 900);
								}
								if e == Gesture::Undo {
									self.ink.undo(&mut d.grey);
								} else {
									self.ink.redo(&mut d.grey);
								}
								continue;
							}
							Some(e @ (Gesture::Pull(..) | Gesture::Close | Gesture::Drawer))
								if !save_failed =>
							{
								pending = Some(e);
								break;
							}
							Some(
								e @ (Gesture::Transform { .. }
								| Gesture::Left
								| Gesture::Right
								| Gesture::Browse),
							) if pdf && !save_failed => {
								pending = Some(e);
								break;
							}
							Some(e @ Gesture::Tap(665..=955, 1990..=2159))
								if pdf && d.browser.zoom.scale > 100 && !save_failed =>
							{
								pending = Some(e);
								break;
							}
							_ => continue,
						}
					} else {
						crate::ui::ink::decode(&r.data)
					};
					if let Some(p) = point {
						if !tap && p.in_range {
							finger.marker(r.cycles);
						}
						if !p.contact {
							held = false;
						}
						if self.ink.side && screens::on_side(p.x, p.y) && p.contact {
							if !held && !save_failed && !p.erase && (tap || !self.ink.drawing()) {
								held = !tap;
								use screens::BarAction::*;
								self.ink.lift();
								let (bx, by) = crate::ui::layout::bar();
								let Some((u, _)) = View::Toolbar.point(p.x - bx, p.y - by) else {
									continue;
								};
								match screens::bar_action(u + screens::SIDE_X as i32) {
									Palette => pending = Some(Gesture::Tools),
									Erase => {
										self.ink.erasing = !self.ink.erasing;
										pending = Some(Gesture::RefreshBar);
									}
									Hide => pending = Some(Gesture::ToggleSide),
									op @ (Undo | Redo) => {
										if !pdf {
											pending = Some(if matches!(op, Undo) {
												Gesture::Undo
											} else {
												Gesture::Redo
											});
											break;
										}
										if matches!(op, Undo) {
											self.ink.undo(&mut d.grey)
										} else {
											self.ink.redo(&mut d.grey)
										}
										continue;
									}
								}
								break;
							}
							self.ink.lift();
							held = !tap;
							continue;
						}
						if p.contact && p.y < crate::ui::status::HEIGHT as i32 {
							self.ink.lift();
							held = !tap;
							continue;
						}
						if p.contact && p.y < 170 && !p.erase {
							let Some((x, y)) = writing_view(pdf, d.shell.local_note(), save_failed)
								.point(p.x, p.y)
							else {
								held = !tap;
								continue;
							};
							let p = crate::ui::ink::Point { x, y, ..p };
							if !held {
								self.ink.lift();
								if save_failed && !pdf {
									if p.x >= 1230 {
										self.draft.fill(0);
										if unsafe {
											notes_open(d.shell.draft_slot, self.draft.as_mut_ptr())
										} == 0
										{
											unsafe {
												self.flatten_exchange();
												draft_copy(self.draft.as_mut_ptr(), MONO, true);
											}
											*down = !tap;
											return Ok(true);
										}
									} else if p.x < 240 {
										due = Some(0);
										*down = !tap;
										home = true;
										stop = true;
										break;
									}
									continue;
								}
								if save_failed && p.x >= 1230 {
									if let Some(t) = destination {
										d.browser.navigate(t, true);
									}
									unsafe {
										pdf_finish(core::ptr::null());
									}
									*down = !tap;
									return Ok(true);
								}
								if save_failed && p.x >= 240 {
									continue;
								}
								if !pdf && (320..635).contains(&p.x) {
									held = !tap;
									pending = Some(Gesture::Paper);
									break;
								}
								if !pdf && !d.shell.local_note() && (635..985).contains(&p.x) {
									move_to_library = true;
									*down = !tap;
									home = true;
									stop = true;
									break;
								}
								if pdf && !save_failed && p.x < 320 {
									held = !tap;
									pending = Some(Gesture::Tap(p.x, p.y));
									break;
								}
								if p.x < 320 || (pdf && (990..1230).contains(&p.x)) {
									if pdf && !save_failed {
										destination = Some(Target::Reader);
									}
									*down = !tap;
									home = true;
									stop = true;
									break;
								}
								if !pdf && (985..1210).contains(&p.x) {
									held = !tap;
									pending = Some(Gesture::Tap(p.x, p.y));
									break;
								}
								if p.x >= 1230 {
									held = !tap;
									pending = Some(Gesture::ToggleSide);
									break;
								}
								held = !tap;
							}
							continue;
						}
						if held {
							continue;
						}
					}
					if let Some((p, changed)) =
						self.ink
							.report(&mut d.grey, &mut previous, r.seq, &r.data, r.cycles)
					{
						if !pdf && (changed || p.contact) {
							due = Some(zephyr::uptime_ms() + 900);
						}
						approach.observe(p, changed, zephyr::uptime_ms());
						unsafe {
							if changed && p.contact && !p.erase {
								ferrari_pen_tool(settings::get(settings::PEN) as u32);
							}
							ferrari_pen_signal(
								r.data[1] as u32,
								r.data[13] as u32,
								r.data[14] as u32,
								p.x,
								p.y,
								r.cycles,
								self.ink.early_lifts,
								self.ink.rejected,
							);
							ferrari_pen_received(
								if changed { 2 } else { p.contact as i32 },
								p.pressure.into(),
								r.cycles,
								p.x,
								p.y,
								p.erase as i32,
							);
						}
					} else {
						unsafe {
							ferrari_pen_received(-1, 0, 0, 0, 0, 0);
						}
					}
				}
				let (events, age, pressure) = self.ink.held_force();
				unsafe {
					ferrari_pen_held(events, age, pressure.into());
				}
				// Keep gauge reads and status updates outside hover and pen scanout.
				if !scanning
					&& !save_failed && !stop
					&& pending.is_none()
					&& !self.ink.busy()
					&& !self.ink.drawing()
					&& approach.remaining(zephyr::uptime_ms()) == 0
					&& zephyr::uptime_ms() >= check_bar
				{
					let now = zephyr::uptime_ms();
					check_bar = now + 1000;
					let bar = d.live();
					let old = battery;
					if now >= check_battery {
						check_battery = now + 60000;
						battery = zephyr::Battery::read().map(|b| b.charge_percent).or(old);
					}
					if bar.utc / 60 != live_bar.utc / 60
						|| bar.pen != live_bar.pen
						|| bar.radio.wifi != live_bar.radio.wifi
						|| bar.radio.bt != live_bar.radio.bt
						|| battery != old
					{
						live_bar = bar;
						let mut strip = Canvas::new(self.toolbar, WIDTH, crate::ui::status::HEIGHT);
						strip.clear();
						crate::ui::status::draw(&mut strip, bar, battery);
						apply(&mut strip, View::Status);
						for (i, &v) in strip.pixels.iter().enumerate() {
							self.ink.pixel(&mut d.grey, i, v >= 128);
						}
					}
				}
			}
			if pending.is_some() && !self.ink.busy() {
				continue;
			}
			let hover = !self.ink.busy() && !stop && approach.remaining(zephyr::uptime_ms()) > 0;
			if !scanning && (self.ink.busy() || hover) {
				let begin = zephyr::uptime_ms();
				panel.begin()?;
				scanning = true;
				unsafe {
					ferrari_pen_started(hover as i32, (zephyr::uptime_ms() - begin) as u32);
				}
			}
			if !self.ink.busy() {
				continue;
			}
			// On a submit/drain error history stays invalid for recovery.
			ink_changed = true;
			d.refresh.valid = false;
			let frame = &mut d.refresh.frames[next].0;
			self.ink.tick(&mut d.grey, &d.refresh.profile, frame);
			if unsafe { ferrari_pen_submit(frame.as_ptr(), self.ink.overflow) } != 0 {
				let _ = panel.end();
				return Err(-501);
			}
			next ^= 1;
		}
	}
}

/// # Safety
/// Called only by the pen worker with exclusive ownership of the panel.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_pen_run() -> i32 {
	let d = unsafe { &mut *DISPLAY.0.get() };
	let w = unsafe { &mut *WRITING.0.get() };
	let rc = w.run(d).err().unwrap_or(0);
	d.status = Status {
		page: 0,
		error: rc,
		frames: 0,
		draw_ms: 0,
		transfer_ms: 0,
		logo_ms: d.status.logo_ms,
	};
	rc
}
