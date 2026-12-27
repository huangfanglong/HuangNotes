//! Work that takes a while, written from top to bottom as `async` code. All of it
//! runs on the thread of the window, between two frames; only what it waits for
//! (the core, a file, some time) is elsewhere.
//!
//! The window calls [`run`] at the start of every frame and gives [`attach`] what
//! wakes it. [`with`] reaches the state of the window from inside a task.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use rune::Tx;

use crate::Window;

type Task = Pin<Box<dyn Future<Output = ()>>>;
type Job = Box<dyn FnOnce(&mut Window, &mut Tx)>;

/// Shared with other threads, which say what can go on.
#[derive(Default)]
struct Ready {
    tasks: Mutex<Vec<u64>>,
    window: Mutex<Option<rune::Waker>>,
    /// Answers that somebody waits for.
    awaited: AtomicUsize,
    /// Something is different that isn't part of the window's state.
    stale: AtomicBool,
}

impl Ready {
    fn add(&self, id: u64) {
        self.tasks.lock().unwrap().push(id);
        let window = self.window.lock().unwrap().clone();
        if let Some(wake) = window {
            wake();
        }
    }
}

struct Named {
    id: u64,
    ready: Arc<Ready>,
}

impl Wake for Named {
    fn wake(self: Arc<Self>) {
        self.ready.add(self.id);
    }
}

#[derive(Default)]
struct Loop {
    tasks: RefCell<HashMap<u64, Task>>,
    next: Cell<u64>,
    ready: Arc<Ready>,
    jobs: RefCell<VecDeque<Job>>,
    now: Cell<f64>,
    timers: RefCell<Vec<(f64, Waker)>>,
}

thread_local! {
    static LOOP: Rc<Loop> = Rc::default();
}

fn this() -> Rc<Loop> {
    LOOP.with(Rc::clone)
}

/// Starts work. It begins in the next frame.
pub fn spawn(work: impl Future<Output = ()> + 'static) {
    let all = this();
    let id = all.next.get() + 1;
    all.next.set(id);
    all.tasks.borrow_mut().insert(id, Box::pin(work));
    all.ready.add(id);
}

/// Tells the tasks of this thread how to wake their window.
pub fn attach(window: rune::Waker) {
    *this().ready.window.lock().unwrap() = Some(window);
}

/// Wakes the window from anywhere, as when a picture has been decoded.
pub fn waker() -> rune::Waker {
    let ready = this().ready.clone();
    Arc::new(move || {
        let window = ready.window.lock().unwrap().clone();
        if let Some(wake) = window {
            wake();
        }
    })
}

/// Has the window drawn anew, from anywhere, when something is known that isn't part of its
/// state, such as which words are in a dictionary.
pub fn redraw() -> rune::Waker {
    let ready = this().ready.clone();
    Arc::new(move || {
        ready.stale.store(true, Ordering::SeqCst);
        let window = ready.window.lock().unwrap().clone();
        if let Some(wake) = window {
            wake();
        }
    })
}

/// Goes on with everything that can. Returns whether something did.
pub fn run(w: &mut Window, now: f64, tx: &mut Tx) -> bool {
    let all = this();
    all.now.set(now);
    let due = {
        let mut timers = all.timers.borrow_mut();
        let (due, later): (Vec<_>, Vec<_>) = timers.drain(..).partition(|(at, _)| *at <= now + 1e-4);
        *timers = later;
        due
    };
    due.into_iter().for_each(|(_, waker)| waker.wake());
    let mut went = all.ready.stale.swap(false, Ordering::SeqCst);
    loop {
        let ready = std::mem::take(&mut *all.ready.tasks.lock().unwrap());
        let jobs = std::mem::take(&mut *all.jobs.borrow_mut());
        if ready.is_empty() && jobs.is_empty() {
            break;
        }
        went = true;
        for id in ready {
            // Taken out meanwhile, so that it can start others.
            let Some(mut task) = all.tasks.borrow_mut().remove(&id) else { continue };
            let waker = Waker::from(Arc::new(Named { id, ready: all.ready.clone() }));
            if task.as_mut().poll(&mut Context::from_waker(&waker)).is_pending() {
                all.tasks.borrow_mut().insert(id, task);
            }
        }
        jobs.into_iter().for_each(|job| job(w, tx));
    }
    if let Some(next) = all.timers.borrow().iter().map(|(at, _)| *at).min_by(f64::total_cmp) {
        tx.wake_at(next);
    }
    went
}

/// Whether something goes on that a test should wait for: not a timer, but
/// everything that is ready or waits for an answer.
pub fn busy() -> bool {
    let all = this();
    let waiting = !all.ready.tasks.lock().unwrap().is_empty() || !all.jobs.borrow().is_empty();
    waiting || all.ready.awaited.load(Ordering::SeqCst) > 0
}

/// Does something with the state of the window and brings the result back.
pub async fn with<R: 'static>(work: impl FnOnce(&mut Window, &mut Tx) -> R + 'static) -> R {
    let (send, receive) = futures::channel::oneshot::channel();
    this().jobs.borrow_mut().push_back(Box::new(move |w, tx| {
        let _ = send.send(work(w, tx));
    }));
    receive.await.expect("the window runs its jobs")
}

/// An answer from another thread.
pub struct Answer<T> {
    receive: futures::channel::oneshot::Receiver<T>,
    ready: Arc<Ready>,
}

/// Gives an answer to whoever waits for it on the thread of the window.
pub struct Reply<T>(futures::channel::oneshot::Sender<T>);

impl<T> Reply<T> {
    pub fn send(self, value: T) {
        let _ = self.0.send(value);
    }
}

pub fn answer<T>() -> (Reply<T>, Answer<T>) {
    let (send, receive) = futures::channel::oneshot::channel();
    let ready = this().ready.clone();
    ready.awaited.fetch_add(1, Ordering::SeqCst);
    (Reply(send), Answer { receive, ready })
}

impl<T> Future for Answer<T> {
    /// Nothing if the other side went away without an answer.
    type Output = Option<T>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context) -> Poll<Option<T>> {
        Pin::new(&mut self.receive).poll(cx).map(Result::ok)
    }
}

impl<T> Drop for Answer<T> {
    fn drop(&mut self) {
        self.ready.awaited.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Waits, by the clock of the window and from now on.
pub fn sleep(time: Duration) -> impl Future<Output = ()> {
    let due = this().now.get() + time.as_secs_f64();
    std::future::poll_fn(move |cx| {
        let all = this();
        if all.now.get() + 1e-4 >= due {
            return Poll::Ready(());
        }
        all.timers.borrow_mut().push((due, cx.waker().clone()));
        Poll::Pending
    })
}

pub const fn ms(count: u64) -> Duration {
    Duration::from_millis(count)
}

/// Does something later, unless it is set again or stopped before.
#[derive(Clone, Default)]
pub struct Timer(Rc<Cell<u64>>);

impl Timer {
    pub fn set(&self, time: Duration, work: impl Future<Output = ()> + 'static) {
        let turn = self.0.get() + 1;
        self.0.set(turn);
        let (current, nap) = (self.0.clone(), sleep(time));
        spawn(async move {
            nap.await;
            if current.get() == turn {
                work.await;
            }
        });
    }

    pub fn stop(&self) {
        self.0.set(self.0.get() + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window;
    use rune::{AppSpec, Env, Runtime};

    fn open() -> Runtime<Window> {
        let mut spec = AppSpec::<Window>::new("Test", (100.0, 100.0), Window::default, window::view);
        spec.poll = Some(window::poll);
        let mut rt = rune::App::new(spec).headless_runtime((100.0, 100.0), Env { system_dark: false, scale: 1.0 });
        rt.state.set(Vec::<u32>::new());
        rt
    }

    async fn push(n: u32) {
        with(move |w, _| w.the_mut::<Vec<u32>>().push(n)).await;
    }

    fn list(rt: &Runtime<Window>) -> &[u32] {
        rt.state.the::<Vec<u32>>()
    }

    #[test]
    fn work_goes_on_from_frame_to_frame() {
        let mut rt = open();
        spawn(async {
            push(1).await;
            sleep(ms(500)).await;
            let length = with(|w, _| w.the::<Vec<u32>>().len()).await;
            push(length as u32 + 10).await;
        });
        rt.frame(0.0);
        assert_eq!(list(&rt), [1]);
        rt.frame(0.3);
        assert_eq!(list(&rt), [1]);
        rt.frame(0.3);
        assert_eq!(list(&rt), [1, 11]);
    }

    #[test]
    fn answers_come_from_other_threads() {
        let mut rt = open();
        let (reply, answer) = answer();
        spawn(async move { push(answer.await.unwrap()).await });
        assert!(busy());
        std::thread::spawn(move || reply.send(7)).join().unwrap();
        rt.frame(0.0);
        assert_eq!((list(&rt), busy()), (&[7][..], false));
    }

    #[test]
    fn a_timer_that_is_set_again_starts_over() {
        let mut rt = open();
        let timer = Timer::default();
        rt.frame(0.0);
        timer.set(ms(100), push(1));
        rt.frame(0.06);
        timer.set(ms(100), push(2));
        rt.frame(0.06);
        assert!(list(&rt).is_empty());
        rt.frame(0.06);
        assert_eq!(list(&rt), [2]);
        timer.set(ms(100), push(3));
        timer.stop();
        rt.frame(0.5);
        assert_eq!(list(&rt), [2]);
    }
}
