//! Native brush footprints. Area coverage is spatially dithered on the
//! black/white fast waveform. No per-pixel allocation or random source.
use super::{canvas::Canvas, ink::Point, settings};
#[derive(Clone, Copy)]
pub struct Brush {
	pub tool: usize,
	pub size: usize,
	pub tone: usize,
	pub eraser: usize,
	pub layer: u32,
}
pub struct Stamp {
	pub r: i32,
	rr: i32,
	coverage: u32,
	seed: u32,
	shape: Shape,
	falloff: u32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
	Round,
	Smooth,
	Chisel,
	Highlight,
	Soft,
	Graphite,
}
impl Brush {
	pub fn current(layer: u32) -> Self {
		Self {
			tool: settings::get(settings::PEN),
			size: settings::get(settings::SIZE),
			tone: settings::get(settings::SHADE),
			eraser: settings::get(settings::ERASE),
			layer,
		}
	}
	pub fn stamp(self, p: Point, force: i32, speed: i32) -> Stamp {
		let speed = speed.clamp(0, 40);
		let force = force.clamp(0, 4096);
		// Radius in sixteenths of a pixel. Speed acts proportionally so a
		// quick downstroke still distinguishes light from firm pressure.
		let tx = (p.tilt[0] as i32).abs().min(900);
		let ty = (p.tilt[1] as i32).abs().min(900);
		let tilt = ((tx * tx + ty * ty) as u32).isqrt().min(700) as i32 / 10;
		let (width, density, shape) = match self.tool {
			0 => (16 + (force * 7 + 128) / 256, 256, Shape::Smooth),
			1 => (53, 256, Shape::Smooth),
			2 => (
				(85 + force / 38) * (192 - speed) / 192,
				222 + force / 100 - speed,
				Shape::Round,
			),
			3 => (
				20 + tilt * tilt / 38 + force / 94,
				75 + force / 23 - tilt / 2,
				Shape::Graphite,
			),
			4 => (34, 229, Shape::Smooth),
			5 => (
				(22 + force / 18) * (128 - speed) / 128,
				216 + force / 96 - speed * 2,
				Shape::Round,
			),
			6 => (272, 80, Shape::Highlight),
			// A fixed oblique nib sweeps out a direction-dependent line.
			// No tangent estimation or singularity at the first contact.
			7 => (176, 256, Shape::Chisel),
			_ => (280 + force / 40, 30 + force / 35, Shape::Soft),
		};
		let w = if p.erase {
			[7, 14, 24][self.eraser] * 16
		} else {
			(width.max(16) * [10, 16, 24][self.size] / 16).max(16)
		};
		Stamp {
			r: w / 16,
			rr: w * w / 256,
			coverage: if p.erase {
				256
			} else {
				(density.clamp(12, 256)
					* [256, 168, 88][if self.tone >= 3 { 0 } else { self.tone }]
					/ 256) as u32
			},
			seed: if matches!(self.tool, 3 | 8) {
				self.layer.wrapping_mul(0x9e3779b9)
			} else {
				0
			},
			shape: if p.erase { Shape::Round } else { shape },
			falloff: if matches!(shape, Shape::Soft | Shape::Graphite) {
				65536 / (w * w / 256).max(1) as u32
			} else {
				0
			},
		}
	}
}
impl Stamp {
	// Project the same nib onto the stroke normal for the vector point.
	pub fn diameter(&self, dx: i32, dy: i32) -> i32 {
		if self.shape != Shape::Chisel {
			return self.r * 2;
		}
		let length = ((dx * dx + dy * dy) as u32).isqrt() as i32;
		if length == 0 {
			return self.r;
		}
		(self.r * (dx + dy).abs() + (self.r / 4).max(2) * (dx - dy).abs() + length / 2) / length
	}

	pub fn covers(&self, x: i32, y: i32, u: i32, v: i32) -> bool {
		let d = u * u + v * v;
		let mut coverage = self.coverage;
		match self.shape {
			Shape::Highlight => {
				if u.abs() > self.r / 2 || v.abs() > self.r {
					return false;
				}
			}
			Shape::Chisel => {
				if (u - v).abs() > self.r || (u + v).abs() > (self.r / 4).max(2) {
					return false;
				}
			}
			_ => {
				if d > self.rr {
					return false;
				}
				if self.falloff != 0 {
					let fade = (d as u32 * self.falloff) >> 8;
					coverage = coverage
						* (256
							- if self.shape == Shape::Soft {
								fade
							} else {
								fade / 2
							}) >> 8;
				}
			}
		}
		if coverage == 256 {
			return true;
		}
		if matches!(self.shape, Shape::Smooth | Shape::Chisel | Shape::Highlight) {
			const ORDER: [u32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
			return ORDER[((x & 3) + 4 * (y & 3)) as usize] * 16 + 8 <= coverage;
		}
		let mut h = ((y * 1620 + x) as u32) ^ self.seed;
		h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
		h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
		(h >> 24) < coverage
	}
}
pub fn preview(c: &mut Canvas, tool: usize, y: i32) {
	let b = Brush {
		tool,
		size: settings::get(settings::SIZE),
		tone: settings::get(settings::SHADE),
		eraser: 1,
		layer: 1,
	};
	for x in 0i32..550 {
		let p = Point {
			x,
			y,
			pressure: 0,
			tilt: [180, 0],
			erase: false,
			contact: true,
			in_range: true,
		};

		let mid = y + ((x - 275).abs() - 138) / 6;
		let s = b.stamp(p, 4096 - (x - 275).abs() * 14, x / 18);
		for u in -s.r..=s.r {
			for v in -s.r..=s.r {
				if s.covers(x + u + 900, mid + v, u, v) {
					c.ink(x + 900 + u, mid + v, 255);
				}
			}
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn pressure_speed_tilt_direction_and_layers() {
		let mut p = Point {
			x: 0,
			y: 0,
			pressure: 0,
			tilt: [0; 2],
			erase: false,
			contact: true,
			in_range: true,
		};
		let mut b = Brush::current(1);
		for tool in 0..9 {
			b.tool = tool;
			let a = b.stamp(p, 500, 0);
			let z = b.stamp(p, 4000, 0);
			if matches!(tool, 1 | 4 | 6 | 7) {
				assert_eq!(a.r, z.r);
			}
			if matches!(tool, 0 | 2 | 3 | 5 | 8) {
				assert!(a.r < z.r);
			}
			if matches!(tool, 2 | 5) {
				assert!(z.r > b.stamp(p, 4000, 40).r);
			}
			if tool == 7 {
				assert!(a.diameter(40, 40) > a.diameter(40, -40) * 2);

				let extent = |sign| {
					(-a.r..=a.r)
						.filter(|&x| a.covers(0, 0, x, x * sign))
						.count()
				};
				assert!(extent(-1) > extent(1) * 2);
			}
			if tool == 3 {
				p.tilt[1] = 600;
				assert!(a.r < b.stamp(p, 500, 0).r);
			}
			if tool == 8 {
				b.layer += 1;
				assert_ne!(a.seed, b.stamp(p, 500, 0).seed);
			}
		}
	}
}

#[cfg(test)]
mod dynamics {
	use super::*;
	#[test]
	fn every_preset_is_monotone_and_eraser_is_independent() {
		let mut p = Point {
			x: 0,
			y: 0,
			pressure: 0,
			tilt: [300, -140],
			erase: false,
			contact: true,
			in_range: true,
		};
		for tool in 0..9 {
			for size in 0..3 {
				for tone in 0..3 {
					let b = Brush {
						tool,
						size,
						tone,
						eraser: 1,
						layer: 2,
					};
					for speed in [0, 10, 40] {
						let mut prev = (0, 0);
						for pressure in (0..=4096).step_by(64) {
							let s = b.stamp(p, pressure, speed);
							assert!(s.r >= prev.0 && s.coverage >= prev.1);
							assert!(s.r > 0 && s.coverage > 0);
							prev = (s.r, s.coverage);
						}
					}
					p.erase = true;
					let e = b.stamp(p, 25, 40);
					assert_eq!(e.r, 14);
					assert!(e.covers(30, 40, 0, 14) && !e.covers(30, 40, 1, 14));
					p.erase = false;
				}
			}
		}
	}
}
