// (Not zero-sized: the impls read a field, and ZST values are modelled
// differently.)
// One dispatch site (`emit`) reached four ways: directly with `A`; from an
// async block polled by a generic executor that captures a `&mut dyn Sink` to
// `B`; from an async block boxed as `Pin<Box<dyn Future>>` (polled through
// the vtable) that captures one to `C`; and from an `async fn` whose argument
// (stored in its coroutine) is one to `E`. Coroutine values are opaque to the
// analysis (Dec 6), so the last three are only covered by the fallback for
// unknown receivers: FSA at `emit` must still list A, B, C and E (`D` is
// never used), or the unguarded rewrite calls the wrong `put`.
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

pub trait Sink {
    fn put(&mut self, n: usize) -> usize;
}

pub struct A(usize);
#[votrace::trace]
impl Sink for A {
    fn put(&mut self, n: usize) -> usize {
        n + self.0
    }
}

pub struct B(usize);
#[votrace::trace]
impl Sink for B {
    fn put(&mut self, n: usize) -> usize {
        n + self.0 * 20
    }
}

pub struct C(usize);
#[votrace::trace]
impl Sink for C {
    fn put(&mut self, n: usize) -> usize {
        n + self.0 * 300
    }
}

// Never used: CHA lists it, a precise FSA doesn't.
pub struct D(usize);
impl Sink for D {
    fn put(&mut self, n: usize) -> usize {
        n + self.0 * 4000
    }
}

pub struct E(usize);
#[votrace::trace]
impl Sink for E {
    fn put(&mut self, n: usize) -> usize {
        n + self.0 * 50000
    }
}

#[inline(never)]
fn emit(s: &mut dyn Sink, n: usize) -> usize {
    s.put(n)
}

// Polls once more after a pending yield, so the coroutine's state (the
// captured receiver) lives across a suspension point.
struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

#[inline(never)]
fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

#[inline(never)]
fn block_on_dyn(mut f: Pin<Box<dyn Future<Output = usize> + '_>>) -> usize {
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

async fn emit_later(s: &mut dyn Sink, n: usize) -> usize {
    YieldOnce(false).await;
    emit(s, n)
}

fn main() {
    let mut a = A(1);
    let mut b = B(1);
    let mut c = C(1);
    let mut e = E(1);

    let x = emit(&mut a, 0);

    let sb: &mut dyn Sink = &mut b;
    let y = block_on(async move {
        YieldOnce(false).await;
        emit(sb, x)
    });

    let sc: &mut dyn Sink = &mut c;
    let z = block_on_dyn(Box::pin(async move {
        YieldOnce(false).await;
        emit(sc, y)
    }));

    let w = block_on(emit_later(&mut e, z));

    votrace::hit(&format!("x={x} y={y} z={z} w={w}"));
}
