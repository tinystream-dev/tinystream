// SPDX-License-Identifier: MPL-2.0

use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

struct Flag(AtomicBool);

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Runs a test's future to the end, on this thread. Time is virtual: when everything waits on a
/// sleep, the clock jumps to the first one's end. [`#[tinystream::test]`](crate::test) uses it.
pub fn run<F: Future>(future: F) -> F::Output {
    let flag = Arc::new(Flag(AtomicBool::new(false)));
    let waker = Waker::from(flag.clone());
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);

    loop {
        flag.0.store(false, Ordering::SeqCst);
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        if !flag.0.load(Ordering::SeqCst) && !super::host::wake_next_sleeper() {
            panic!("the test waits for something that never happens: nothing it waits on is up to tinystream");
        }
    }
}
