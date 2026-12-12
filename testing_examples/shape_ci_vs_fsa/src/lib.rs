pub trait Shape {
    fn area(&self) -> f64;
}

pub struct Circle {
    pub r: f64,
}
pub struct Square {
    pub side: f64,
}
pub struct Triangle {
    pub b: f64,
    pub h: f64,
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        3.14159 * self.r * self.r
    }
}
impl Shape for Square {
    fn area(&self) -> f64 {
        self.side * self.side
    }
}
impl Shape for Triangle {
    fn area(&self) -> f64 {
        0.5 * self.b * self.h
    }
}

// The slide's `total`: the call site both analyses are asked about.
#[inline(never)]
pub fn total(s: &dyn Shape) -> f64 {
    s.area()
}

// Another use of `dyn Shape` (paths.rs): Square goes through here, never through `total`.
#[inline(never)]
pub fn report(s: &dyn Shape) -> f64 {
    s.area() * 2.0
}
