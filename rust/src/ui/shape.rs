//! Shapes on the canvas, filled with antialiased edges: a pixel takes
//! ink in proportion to how much of it lies inside the shape, which the
//! signed distance from the centre of the pixel to the edge tells.

use super::canvas::Canvas;
use super::real;

/// A point of the canvas, in pixels; `y` grows downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
	pub x: f32,
	pub y: f32,
}

impl Point {
	pub const fn new(x: f32, y: f32) -> Self {
		Self { x, y }
	}

	pub fn add(self, other: Self) -> Self {
		Self::new(self.x + other.x, self.y + other.y)
	}

	pub fn sub(self, other: Self) -> Self {
		Self::new(self.x - other.x, self.y - other.y)
	}

	pub fn scale(self, factor: f32) -> Self {
		Self::new(self.x * factor, self.y * factor)
	}

	#[cfg(test)]
	pub fn dot(self, other: Self) -> f32 {
		self.x * other.x + self.y * other.y
	}

	pub fn length(self) -> f32 {
		real::sqrt(self.x * self.x + self.y * self.y)
	}

	#[cfg(test)]
	pub fn perp(self) -> Self {
		Self::new(-self.y, self.x)
	}

	pub fn abs(self) -> Self {
		Self::new(self.x.abs(), self.y.abs())
	}
}

/// Lay ink on every pixel of the canvas inside the rectangle from `a`
/// to `b`, as much as `ink` says of the centre of the pixel: 255 for
/// solid, 0 for none.
pub fn fill_with(canvas: &mut Canvas<'_>, a: Point, b: Point, ink: impl Fn(Point) -> u8) {
	let left = (real::floor(a.x) as i32).clamp(0, canvas.width as i32);
	let top = (real::floor(a.y) as i32).clamp(0, canvas.height as i32);
	let right = (real::ceil(b.x) as i32).clamp(0, canvas.width as i32);
	let bottom = (real::ceil(b.y) as i32).clamp(0, canvas.height as i32);

	for y in top..bottom {
		for x in left..right {
			canvas.ink(x, y, ink(Point::new(x as f32 + 0.5, y as f32 + 0.5)));
		}
	}
}

/// Fill a shape within the rectangle from `a` to `b`: every pixel
/// whose signed distance to the edge is negative takes `ink`, thinned
/// over the pixel the edge passes through.
pub fn fill(canvas: &mut Canvas<'_>, a: Point, b: Point, ink: u8, distance: impl Fn(Point) -> f32) {
	fill_with(
		canvas,
		a.add(Point::new(-1.0, -1.0)),
		b.add(Point::new(1.0, 1.0)),
		|p| coverage(distance(p), ink),
	);
}

/// The ink a pixel takes when the edge of a shape passes it at the
/// signed distance `d`: the part of the pixel inside, of the ink `ink`.
pub fn coverage(d: f32, ink: u8) -> u8 {
	real::round((0.5 - d).clamp(0.0, 1.0) * ink as f32) as u8
}

/// Fill a triangle.
#[cfg(test)]
pub fn triangle(canvas: &mut Canvas<'_>, a: Point, b: Point, c: Point, ink: u8) {
	let low = Point::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y));
	let high = Point::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y));
	fill(canvas, low, high, ink, |p| triangle_distance(p, a, b, c));
}

/// Fill a rectangle with round corners of the radius `radius`, which
/// may be 0.
pub fn round_rect(canvas: &mut Canvas<'_>, corner: Point, size: Point, radius: f32, ink: u8) {
	fill(canvas, corner, corner.add(size), ink, |p| {
		round_rect_distance(p, corner, size, radius)
	});
}

/// The signed distance to a ring: negative within its thickness.
#[cfg(test)]
pub fn ring_distance(p: Point, centre: Point, radius: f32, half_thickness: f32) -> f32 {
	(p.sub(centre).length() - radius).abs() - half_thickness
}

/// The signed distance to a rectangle with round corners: negative
/// inside.
pub fn round_rect_distance(p: Point, corner: Point, size: Point, radius: f32) -> f32 {
	let half = size.scale(0.5);
	let q = p
		.sub(corner.add(half))
		.abs()
		.sub(half)
		.add(Point::new(radius, radius));
	let outside = Point::new(q.x.max(0.0), q.y.max(0.0));
	outside.length() + q.x.max(q.y).min(0.0) - radius
}

/// The signed distance to the wedge that opens from `apex` in the
/// direction `direction`, a unit vector, with the half-angle whose
/// tangent is `half_tangent`: negative inside.  It is the distance to
/// the nearer of the two edges of the wedge, and grows with the
/// distance from the apex.
#[cfg(test)]
pub fn wedge_distance(p: Point, apex: Point, direction: Point, half_tangent: f32) -> f32 {
	let v = p.sub(apex);
	let along = v.dot(direction);
	let across = v.dot(direction.perp()).abs();
	(across - along * half_tangent) / (real::sqrt(1.0 + half_tangent * half_tangent))
}

/// The signed distance to the edge of the triangle `a b c`, negative
/// inside; the way Inigo Quilez writes it.
#[cfg(test)]
pub fn triangle_distance(p: Point, a: Point, b: Point, c: Point) -> f32 {
	let e = [b.sub(a), c.sub(b), a.sub(c)];
	let v = [p.sub(a), p.sub(b), p.sub(c)];
	let mut pq = [Point::new(0.0, 0.0); 3];

	for i in 0..3 {
		let t = (v[i].dot(e[i]) / e[i].dot(e[i])).clamp(0.0, 1.0);
		pq[i] = v[i].sub(e[i].scale(t));
	}
	let winding = (e[0].x * e[2].y - e[0].y * e[2].x).signum();
	let d = [
		(
			pq[0].dot(pq[0]),
			winding * (v[0].x * e[0].y - v[0].y * e[0].x),
		),
		(
			pq[1].dot(pq[1]),
			winding * (v[1].x * e[1].y - v[1].y * e[1].x),
		),
		(
			pq[2].dot(pq[2]),
			winding * (v[2].x * e[2].y - v[2].y * e[2].x),
		),
	];
	let best = d
		.iter()
		.copied()
		.fold(d[0], |best, d| if d.0 < best.0 { d } else { best });

	-real::sqrt(best.0) * best.1.signum()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_triangle_covers_its_pixels() {
		let mut pixels = [0u8; 10 * 10];
		let mut canvas = Canvas::new(&mut pixels, 10, 10);

		triangle(
			&mut canvas,
			Point::new(1.0, 9.0),
			Point::new(9.0, 9.0),
			Point::new(5.0, 1.0),
			255,
		);

		assert_eq!(canvas.ink_at(5, 8), 255);
		assert_eq!(canvas.ink_at(5, 5), 255);
		assert_eq!(canvas.ink_at(2, 2), 0);
		assert_eq!(canvas.ink_at(8, 2), 0);
		assert_eq!(canvas.ink_at(5, 0), 0);
	}

	#[test]
	fn an_edge_is_antialiased() {
		let mut pixels = [0u8; 4];
		let mut canvas = Canvas::new(&mut pixels, 4, 1);

		fill(
			&mut canvas,
			Point::new(0.0, 0.0),
			Point::new(4.0, 1.0),
			255,
			|p| p.x - 2.0,
		);

		assert_eq!(pixels, [255, 255, 0, 0]);
	}

	#[test]
	fn distances_are_negative_inside() {
		let corner = Point::new(10.0, 10.0);

		assert!(ring_distance(Point::new(8.0, 5.0), Point::new(5.0, 5.0), 3.0, 1.0) < 0.0);
		assert!(ring_distance(Point::new(5.0, 5.0), Point::new(5.0, 5.0), 3.0, 1.0) > 0.0);
		assert!(
			round_rect_distance(Point::new(11.0, 11.0), corner, Point::new(10.0, 10.0), 2.0) < 0.0
		);
		assert!(
			round_rect_distance(Point::new(10.0, 10.0), corner, Point::new(10.0, 10.0), 2.0) > 0.0
		);
		assert!(
			triangle_distance(
				Point::new(4.0, 4.0),
				Point::new(0.0, 8.0),
				Point::new(8.0, 8.0),
				Point::new(4.0, 0.0)
			) < 0.0
		);
		assert!(
			triangle_distance(
				Point::new(1.0, 1.0),
				Point::new(0.0, 8.0),
				Point::new(8.0, 8.0),
				Point::new(4.0, 0.0)
			) > 0.0
		);
		let up = Point::new(0.0, -1.0);
		assert!(wedge_distance(Point::new(0.0, -5.0), Point::new(0.0, 0.0), up, 0.3) < 0.0);
		assert!(wedge_distance(Point::new(5.0, -5.0), Point::new(0.0, 0.0), up, 0.3) > 0.0);
	}
}
