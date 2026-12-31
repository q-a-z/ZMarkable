// Inputs are sampled by the watchdog owner. Only the display owner may
// park the digitizer, after completing the active waveform and autosave.
use core::sync::atomic::{AtomicI64, AtomicU8, Ordering::Relaxed};
pub const SWITCH: u8 = 5;
const GAP: i64 = 550;
static REQUEST: AtomicU8 = AtomicU8::new(0);
static LAST: AtomicI64 = AtomicI64::new(0);
pub fn activity(now: i64) {
	LAST.store(now, Relaxed);
}
pub fn request(now: i64, minutes: i64) -> u8 {
	let req = REQUEST.swap(0, Relaxed);
	if req != 0 {
		return req;
	}
	if minutes > 0 && now - LAST.load(Relaxed) >= minutes * 60000 {
		3
	} else {
		0
	}
}
#[derive(Default)]
pub struct Keys {
	down: Option<i64>,
	lid: bool,
	count: u8,
	last_up: i64,
	since: Option<i64>,
}
impl Keys {
	fn sample(&mut self, now: i64, pressed: bool, cover: i32) -> u8 {
		let mut event = 0;
		// Defer sleep until we know whether this is a shortcut. Holding
		// power remains entirely under guard::Guard.
		if self.down.is_none() && self.count != 0 && now - self.last_up > GAP {
			if self.count == 1 { event = 1; }
			self.count = 0;
		}
		if pressed {
			self.down.get_or_insert(now);
		} else if let Some(t) = self.down.take() {
			if (35..=550).contains(&(now-t)) && (self.count == 0 || t-self.last_up >= 40) {
				self.last_up = now;
				self.count += 1;
				if self.count == 3 {
					self.count = 0;
					return SWITCH;
				}
			} else if (551..1000).contains(&(now-t)) {
				self.count = 0;
				event = 1;
			} else if now-t >= 1000 { self.count = 0; }
		}
		if cover < 0 || (cover == 1) == self.lid {
			self.since = None;
		} else if now - *self.since.get_or_insert(now) >= 160 {
			self.count = 0;
			self.lid = cover == 1;
			self.since = None;
			event = if self.lid { 2 } else { 4 };
		}
		event
	}
	#[cfg(not(test))]
	pub fn poll(&mut self, now: i64, pressed: bool) {
		unsafe extern "C" {
			fn ferrari_folio() -> i32;
			fn ferrari_page_ready();
		}
		let cover = if crate::ui::settings::get(crate::ui::settings::FOLIO) == 0 {
			unsafe { ferrari_folio() }
		} else {
			-1
		};
		let event = self.sample(now, pressed, cover);
		if event != 0 {
			let _ = REQUEST.fetch_update(Relaxed, Relaxed, |old| (old != SWITCH).then_some(event));
			unsafe { ferrari_page_ready() }
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn cover_and_button() {
		let mut k = Keys::default();
		assert_eq!(k.sample(1, true, 1), 0);
		assert_eq!(k.sample(101, false, 0), 0);
		assert_eq!(k.sample(201, false, 1), 0);
		assert_eq!(k.sample(361, false, 1), 2);
		assert_eq!(k.sample(401, false, 1), 0);
		assert_eq!(k.sample(501, false, 0), 0);
		assert_eq!(k.sample(701, false, 0), 4);
		k.sample(900, true, -1);
		assert_eq!(k.sample(2100, false, -1), 0);
		activity(3000);
		assert_eq!(request(62999, 1), 0);
		assert_eq!(request(63000, 1), 3);
		assert_eq!(request(9999999, 0), 0);
	}
}

#[cfg(test)]
#[test]
fn power_sequences() {
    fn events(seq: &[(i64,i64)]) -> Vec<u8> {
        let mut keys=Keys::default();
        (0..4000).step_by(20).map(|t|keys.sample(t,seq.iter().any(|&(a,b)|a<=t && t<b),-1)).filter(|&e|e!=0).collect()
    }
    assert_eq!(events(&[(0,100)]), [1]);
    assert!(events(&[(0,100),(240,340)]).is_empty());
    assert_eq!(events(&[(0,100),(240,340),(500,600)]), [SWITCH]);
    assert_eq!(events(&[(0,100),(920,1020),(1300,1400)]), [1]);
    assert!(events(&[(0,100),(240,340),(500,1700)]).is_empty());
    assert_eq!(events(&[(0,100),(120,140),(200,280)]), []);
}
