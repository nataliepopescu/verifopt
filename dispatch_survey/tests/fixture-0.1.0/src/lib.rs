#![no_std]
pub trait Shape { fn area(&self) -> u32; fn name(&self) -> &'static str; }
pub struct Sq(u32); pub struct Ci(u32);
impl Shape for Sq { fn area(&self) -> u32 { self.0 * self.0 } fn name(&self) -> &'static str { "sq" } }
impl Shape for Ci { fn area(&self) -> u32 { 3 * self.0 } fn name(&self) -> &'static str { "ci" } }
// manual enum dispatch: should be detected
pub enum AnyShape { Sq(Sq), Ci(Ci) }
impl Shape for AnyShape {
    fn area(&self) -> u32 { match self { AnyShape::Sq(s) => s.area(), AnyShape::Ci(c) => c.area() } }
    fn name(&self) -> &'static str { match self { Self::Sq(s) => s.name(), Self::Ci(c) => Shape::name(c) } }
}
// near miss: one method does real work - partial, not manual
pub enum Mixed { A(Sq), B(Ci) }
impl Shape for Mixed {
    fn area(&self) -> u32 { match self { Mixed::A(s) => s.area(), Mixed::B(c) => c.area() } }
    fn name(&self) -> &'static str { "mixed" }
}
#[enum_dispatch::enum_dispatch(Shape)]
pub enum Viaattr { Sq(Sq), Ci(Ci) }
// tock-style hand-rolled vtable: data pointer + fn pointer
pub struct DynDefCallRef { data: *const (), callback: fn(*const ()) }
// fn table
pub struct Ops { open: fn(u32) -> u32, close: fn(u32) }
pub static HANDLERS: [fn(); 2] = [f1, f2];
fn f1() {} fn f2() {}
// dyn uses
pub struct Holder { shapes: alloc::vec::Vec<alloc::boxed::Box<dyn Shape + Send>>, cb: &'static dyn Fn(u32) -> u32 }
pub fn total(s: &[&dyn Shape]) -> u32 { s.iter().map(|x| x.area()).sum() }
pub fn generic<T: Shape>(t: &T) -> u32 { t.area() }
pub fn opaque(t: impl Shape) -> u32 { t.area() }
pub fn any(a: &dyn core::any::Any) -> bool { a.downcast_ref::<u32>().is_some() }
// we use an enum here to avoid dynamic dispatch and keep the vtable out of flash
