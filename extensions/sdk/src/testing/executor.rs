// SPDX-License-Identifier: MPL-2.0

use std::cell::{Cell, RefCell};
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

struct Flag(AtomicBool);

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Flag {
    fn new(woken: bool) -> Arc<Self> {
        Arc::new(Flag(AtomicBool::new(woken)))
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::SeqCst)
    }

    fn woken(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

type Task = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    /// Tasks spawned since the executor last looked.
    static SPAWNED: RefCell<Vec<Task>> = const { RefCell::new(Vec::new()) };
    /// Futures waiting for every task to wait on something, and whether it happened.
    static SETTLING: RefCell<Vec<(Rc<Cell<bool>>, Waker)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn spawn(task: Task) {
    SPAWNED.with(|s| s.borrow_mut().push(task));
}

/// Waits until everything spawned waits on something only the test or the clock can give.
pub(crate) async fn settle() {
    Settle { done: None }.await
}

struct Settle {
    done: Option<Rc<Cell<bool>>>,
}

impl Future for Settle {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        match &self.done {
            Some(done) if done.get() => Poll::Ready(()),
            _ => {
                let done = self.done.get_or_insert_with(|| Rc::new(Cell::new(false))).clone();
                SETTLING.with(|s| s.borrow_mut().push((done, cx.waker().clone())));
                Poll::Pending
            },
        }
    }
}

/// Runs a test's future to the end, on this thread, along with what it spawns. Time is virtual:
/// when everything waits on a sleep, the clock jumps to the first one's end.
/// [`#[tinysdk::test]`](crate::test) uses it.
pub fn run<F: Future>(future: F) -> F::Output {
    SPAWNED.with(|s| s.borrow_mut().clear());
    SETTLING.with(|s| s.borrow_mut().clear());

    let flag = Flag::new(false);
    let waker = Waker::from(flag.clone());
    let mut future = pin!(future);
    let mut tasks: Vec<(Task, Arc<Flag>)> = Vec::new();

    loop {
        flag.take();
        if let Poll::Ready(output) = future.as_mut().poll(&mut Context::from_waker(&waker)) {
            return output;
        }

        loop {
            let spawned = SPAWNED.with(|s| std::mem::take(&mut *s.borrow_mut()));
            tasks.extend(spawned.into_iter().map(|task| (task, Flag::new(true))));
            let mut polled = false;
            tasks.retain_mut(|(task, flag)| {
                if !flag.take() {
                    return true;
                }
                polled = true;
                let waker = Waker::from(flag.clone());
                task.as_mut().poll(&mut Context::from_waker(&waker)).is_pending()
            });
            if !polled && SPAWNED.with(|s| s.borrow().is_empty()) {
                break;
            }
        }

        if flag.woken() || tasks.iter().any(|(_, f)| f.woken()) {
            continue;
        }
        let settling = SETTLING.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if !settling.is_empty() {
            for (done, waker) in settling {
                done.set(true);
                waker.wake();
            }
            continue;
        }
        if !super::host::wake_next_sleeper() {
            panic!("the test waits for something that never happens: nothing it waits on is up to tinystream");
        }
    }
}
