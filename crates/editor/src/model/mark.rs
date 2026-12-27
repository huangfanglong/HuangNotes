//! What is laid over text, such as italics or a link.

use std::ops::Deref;
use std::rc::Rc;

use serde_json::Value;

use super::{Attrs, MarkKind};

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub attrs: Attrs,
}

impl Mark {
    pub fn new(kind: MarkKind) -> Self {
        Self { kind, attrs: Attrs::filled(kind.defaults(), &Value::Null) }
    }

    /// With these properties, and all others as usual.
    pub fn with(kind: MarkKind, attrs: &Value) -> Self {
        Self { kind, attrs: Attrs::filled(kind.defaults(), attrs) }
    }
}

/// The marks of a piece of text, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks(Option<Rc<[Mark]>>);

impl Deref for Marks {
    type Target = [Mark];
    fn deref(&self) -> &[Mark] {
        self.0.as_deref().unwrap_or_default()
    }
}

impl From<Vec<Mark>> for Marks {
    fn from(marks: Vec<Mark>) -> Self {
        Self((!marks.is_empty()).then(|| marks.into()))
    }
}

impl Marks {
    pub const NONE: Self = Self(None);

    pub fn find(&self, kind: MarkKind) -> Option<&Mark> {
        self.iter().find(|mark| mark.kind == kind)
    }

    pub fn has(&self, kind: MarkKind) -> bool {
        self.find(kind).is_some()
    }

    /// Adds a mark, unless one that is there forbids it. Those that it forbids go.
    pub fn add(&self, mark: &Mark) -> Self {
        let mut out = Vec::with_capacity(self.len() + 1);
        let mut placed = false;
        for other in self.iter() {
            if other == mark {
                return self.clone();
            }
            if mark.kind.excludes(other.kind) {
                continue;
            }
            if other.kind.excludes(mark.kind) {
                return self.clone();
            }
            if !placed && other.kind > mark.kind {
                out.push(mark.clone());
                placed = true;
            }
            out.push(other.clone());
        }
        if !placed {
            out.push(mark.clone());
        }
        out.into()
    }

    pub fn without(&self, mark: &Mark) -> Self {
        if self.contains(mark) {
            self.iter().filter(|other| *other != mark).cloned().collect::<Vec<_>>().into()
        } else {
            self.clone()
        }
    }

    pub fn without_kind(&self, kind: MarkKind) -> Self {
        if self.has(kind) {
            self.iter().filter(|other| other.kind != kind).cloned().collect::<Vec<_>>().into()
        } else {
            self.clone()
        }
    }

    /// The same, for the children of any node.
    pub(crate) fn allowed_in_or_block(&self, kind: super::Kind) -> Self {
        if self.is_empty() { Self::NONE } else { self.allowed_in(kind) }
    }

    /// Those that text in a node of this kind can have.
    pub fn allowed_in(&self, kind: super::Kind) -> Self {
        if self.iter().all(|mark| kind.allows(mark.kind)) {
            return self.clone();
        }
        self.iter().filter(|mark| kind.allows(mark.kind)).cloned().collect::<Vec<_>>().into()
    }
}
