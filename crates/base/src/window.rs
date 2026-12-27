//! The state of the window: its parts, each with a handle, and what they share.
//!
//! A part is anything with a state of its own, such as an open sheet. Its views and
//! handlers hold its [`Id`], which costs nothing to copy, and ask the window for it.
//! What there is only one of, such as the settings, is found by its type.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use rune::{Cx, El, KeyEvent, Tx, el};

use crate::api::{CallError, Result};
use crate::keyboard::{self, Keyboard};
use crate::pictures::{self, Pictures};
use crate::tasks;
use crate::theme::{Accent, Theme};
use crate::ui::{ask::Question, menu::Menu, toast::Toasts};

/// Stands for a part of the window.
pub struct Id<T>(u64, PhantomData<fn() -> T>);

impl<T> Id<T> {
    pub fn number(self) -> u64 {
        self.0
    }
}
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T> Eq for Id<T> {}
impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Draws the whole window.
pub type Root = fn(&Window, &mut Cx<Window>) -> El;

/// Does what follows from the state, and says whether that changed something.
pub type Follow = fn(&mut Window, &mut Tx) -> bool;

/// Does what belongs to a key that nobody else took, and says whether there was something.
pub type Keys = fn(&mut Window, &KeyEvent, &mut Tx) -> bool;

pub struct Window {
    parts: HashMap<u64, Box<dyn Any>>,
    single: HashMap<TypeId, Box<dyn Any>>,
    next: u64,
    pub root: Root,
    /// Runs before every frame, for what no single handler is responsible for, such as
    /// reading what a page needs that has just been opened.
    pub follow: Option<Follow>,
    /// Shortcuts of the whole window. They also work while nothing has the keyboard.
    pub keys: Option<Keys>,
    pub theme: Theme,
    pub menu: Option<Menu>,
    pub toasts: Toasts,
    pub question: Option<Question>,
    pub(crate) keyboard: Keyboard,
    pub(crate) pictures: Pictures,
}

impl Default for Window {
    fn default() -> Self {
        Self::new(|_, _| el())
    }
}

impl Window {
    pub fn new(root: Root) -> Self {
        Self {
            parts: HashMap::new(),
            single: HashMap::new(),
            next: 1,
            root,
            follow: None,
            keys: None,
            theme: Theme::new(false, Accent::default()),
            menu: None,
            toasts: Toasts::default(),
            question: None,
            keyboard: Keyboard::default(),
            pictures: Pictures::default(),
        }
    }

    pub fn add<T: 'static>(&mut self, part: T) -> Id<T> {
        let id = Id(self.next, PhantomData);
        self.next += 1;
        self.parts.insert(id.0, Box::new(part));
        id
    }

    /// Nothing once the part is gone, as when its tab was closed.
    pub fn get<T: 'static>(&self, id: Id<T>) -> Option<&T> {
        self.parts.get(&id.0)?.downcast_ref()
    }

    pub fn get_mut<T: 'static>(&mut self, id: Id<T>) -> Option<&mut T> {
        self.parts.get_mut(&id.0)?.downcast_mut()
    }

    pub fn remove<T: 'static>(&mut self, id: Id<T>) -> Option<T> {
        self.parts.remove(&id.0)?.downcast().ok().map(|part| *part)
    }

    /// Works on a part that needs the window as well. Meanwhile the window is without it.
    pub fn lend<T: 'static, R>(&mut self, id: Id<T>, work: impl FnOnce(&mut T, &mut Self) -> R) -> Option<R> {
        let mut part = self.parts.remove(&id.0)?;
        let result = part.downcast_mut().map(|part| work(part, self));
        self.parts.insert(id.0, part);
        result
    }

    /// Puts something in of which there is only one.
    pub fn set<T: 'static>(&mut self, single: T) {
        self.single.insert(TypeId::of::<T>(), Box::new(single));
    }

    pub fn the<T: 'static>(&self) -> &T {
        self.single.get(&TypeId::of::<T>()).and_then(|s| s.downcast_ref()).unwrap_or_else(|| missing::<T>())
    }

    pub fn the_mut<T: 'static>(&mut self) -> &mut T {
        self.single.get_mut(&TypeId::of::<T>()).and_then(|s| s.downcast_mut()).unwrap_or_else(|| missing::<T>())
    }

    pub fn has<T: 'static>(&self) -> bool {
        self.single.contains_key(&TypeId::of::<T>())
    }

    /// Like `lend`, for what there is only one of.
    pub fn with<T: 'static, R>(&mut self, work: impl FnOnce(&mut T, &mut Self) -> R) -> R {
        let mut single = self.single.remove(&TypeId::of::<T>()).unwrap_or_else(|| missing::<T>());
        let result = work(single.downcast_mut().expect("kept under its type"), self);
        self.single.insert(TypeId::of::<T>(), single);
        result
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.show(text.into(), None, false);
    }

    /// With a button for what can be done about it.
    pub fn offer(&mut self, text: impl Into<String>, label: &str, run: impl Fn(&mut Self, &mut Tx) + 'static) {
        self.toasts.show(text.into(), Some((label.into(), std::rc::Rc::new(run))), false);
    }

    pub fn fail(&mut self, error: &CallError) {
        self.toasts.show(error.message.clone(), None, true);
    }
}

fn missing<T>() -> ! {
    panic!("the window has no {}", std::any::type_name::<T>())
}

/// Does something with the window from inside a task.
pub async fn with<R: 'static>(work: impl FnOnce(&mut Window, &mut Tx) -> R + 'static) -> R {
    tasks::with(work).await
}

/// Runs something the user asked for and shows why if it fails.
pub fn attempt(work: impl Future<Output = Result<()>> + 'static) {
    tasks::spawn(async move {
        if let Err(error) = work.await {
            with(move |w, _| w.fail(&error)).await;
        }
    });
}

/// Goes on with the tasks and with what the window does by the clock.
pub fn poll(w: &mut Window, now: f64, tx: &mut Tx) -> bool {
    let faded = w.toasts.fade(now, tx);
    let went = tasks::run(w, now, tx);
    let followed = w.follow.is_some_and(|follow| follow(w, tx));
    let pictures = pictures::follow(w);
    went || faded || followed || pictures
}

pub fn on_key(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    w.keys.is_some_and(|keys| keys(w, event, tx))
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    (w.root)(w, cx).on_paste_content(keyboard::paste)
}

/// The app around a window, with what can't be said in its spec.
pub fn app(spec: rune::AppSpec<Window>) -> rune::App<Window> {
    rune::App::new(spec).on_ime(keyboard::compose)
}
