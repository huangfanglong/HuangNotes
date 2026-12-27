//! Nodes and lists of nodes.

use std::fmt;
use std::rc::Rc;

use serde_json::{Map, Value};

use super::{Kind, Mark, MarkKind, Marks, Match, Slice};

/// The properties of a node or a mark. Those that this version doesn't know are kept.
#[derive(Clone, Debug, Default)]
pub struct Attrs(Option<Rc<Map<String, Value>>>);

impl PartialEq for Attrs {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl Attrs {
    /// What is given, over what is usual.
    pub(super) fn filled(defaults: Value, given: &Value) -> Self {
        let Value::Object(mut all) = defaults else { return Self(None) };
        if let Value::Object(given) = given {
            all.extend(given.iter().map(|(name, value)| (name.clone(), value.clone())));
        }
        Self((!all.is_empty()).then(|| Rc::new(all)))
    }

    pub fn get(&self, name: &str) -> &Value {
        static NULL: Value = Value::Null;
        self.0.as_ref().and_then(|all| all.get(name)).unwrap_or(&NULL)
    }

    pub fn text(&self, name: &str) -> &str {
        self.get(name).as_str().unwrap_or_default()
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name).as_f64()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get(name).as_bool().unwrap_or(false)
    }

    pub fn set(&self, name: &str, value: Value) -> Self {
        let mut all = self.0.as_deref().cloned().unwrap_or_default();
        all.insert(name.into(), value);
        Self(Some(Rc::new(all)))
    }

    pub fn value(&self) -> Value {
        self.0.as_ref().map_or(Value::Null, |all| Value::Object((**all).clone()))
    }

    pub(super) fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

/// Nodes beside each other. Text next to text with the same marks is one node.
#[derive(Clone, Debug, Default)]
pub struct Fragment {
    nodes: Rc<Vec<Node>>,
    size: usize,
}

impl PartialEq for Fragment {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.nodes, &other.nodes) || (self.size == other.size && self.nodes == other.nodes)
    }
}

impl From<Node> for Fragment {
    fn from(node: Node) -> Self {
        Self::new(vec![node])
    }
}

impl From<Vec<Node>> for Fragment {
    fn from(nodes: Vec<Node>) -> Self {
        let mut joined: Vec<Node> = Vec::with_capacity(nodes.len());
        nodes.into_iter().for_each(|node| push(&mut joined, node));
        Self::new(joined)
    }
}

/// Adds a node at the end, or to the text that is there.
pub(super) fn push(nodes: &mut Vec<Node>, node: Node) {
    if let (Some(last), Some(text)) = (nodes.last_mut(), node.text())
        && let Some(before) = last.text()
        && last.marks() == node.marks()
    {
        *last = Node::text_with([before, text].concat(), node.marks().clone());
    } else {
        nodes.push(node);
    }
}

impl Fragment {
    pub(super) fn new(nodes: Vec<Node>) -> Self {
        let size = nodes.iter().map(Node::size).sum();
        Self { nodes: Rc::new(nodes), size }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Node> {
        self.nodes.get(index)
    }

    pub fn first(&self) -> Option<&Node> {
        self.nodes.first()
    }

    pub fn last(&self) -> Option<&Node> {
        self.nodes.last()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Node> {
        self.nodes.iter()
    }

    pub fn append(&self, other: &Self) -> Self {
        if other.is_empty() {
            return self.clone();
        }
        if self.is_empty() {
            return other.clone();
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(self.len() + other.len());
        nodes.extend(self.iter().cloned());
        push(&mut nodes, other.nodes[0].clone());
        nodes.extend(other.iter().skip(1).cloned());
        Self::new(nodes)
    }

    pub fn cut(&self, from: usize, to: usize) -> Self {
        if from == 0 && to >= self.size {
            return self.clone();
        }
        let mut out = Vec::new();
        let mut at = 0;
        for node in self.iter() {
            if at >= to {
                break;
            }
            let end = at + node.size();
            if end > from {
                out.push(if at >= from && end <= to {
                    node.clone()
                } else if node.is_text() {
                    node.cut(from.saturating_sub(at), (to - at).min(node.size()))
                } else {
                    node.cut(from.saturating_sub(at + 1), (to.saturating_sub(at + 1)).min(node.content().size))
                });
            }
            at = end;
        }
        Self::new(out)
    }

    pub fn by_index(&self, from: usize, to: usize) -> Self {
        if from >= to {
            return Self::default();
        }
        if from == 0 && to == self.len() { self.clone() } else { Self::new(self.nodes[from..to].to_vec()) }
    }

    pub fn replace(&self, index: usize, node: Node) -> Self {
        let mut nodes = (*self.nodes).clone();
        nodes[index] = node;
        Self::new(nodes)
    }

    /// Which node a position lies in or before, and where that begins.
    pub fn find(&self, pos: usize) -> (usize, usize) {
        if pos == 0 {
            return (0, 0);
        }
        if pos >= self.size {
            return (self.len(), self.size);
        }
        let mut at = 0;
        for (index, node) in self.iter().enumerate() {
            let end = at + node.size();
            if end >= pos {
                return if end == pos { (index + 1, end) } else { (index, at) };
            }
            at = end;
        }
        (self.len(), self.size)
    }
}

/// A node with all that is in it. A copy of it costs nothing.
#[derive(Clone)]
pub struct Node(Rc<Inner>);

struct Inner {
    kind: Kind,
    attrs: Attrs,
    marks: Marks,
    content: Fragment,
    text: Option<Rc<str>>,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0, &other.0);
        Rc::ptr_eq(a, b)
            || (a.kind == b.kind
                && a.text == b.text
                && a.attrs == b.attrs
                && a.marks == b.marks
                && a.content == b.content)
    }
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.text() {
            Some(text) => write!(f, "{text:?}"),
            None if self.kind().is_leaf() => f.write_str(self.kind().name()),
            None => {
                write!(f, "{}(", self.kind().name())?;
                for (i, node) in self.content().iter().enumerate() {
                    write!(f, "{}{node:?}", if i > 0 { ", " } else { "" })?;
                }
                f.write_str(")")
            }
        }
    }
}

impl Node {
    pub fn new(kind: Kind, content: impl Into<Fragment>) -> Self {
        Self::with(kind, &Value::Null, content.into())
    }

    pub fn with(kind: Kind, attrs: &Value, content: Fragment) -> Self {
        Self(Rc::new(Inner {
            kind,
            attrs: Attrs::filled(kind.defaults(), attrs),
            marks: Marks::NONE,
            content,
            text: None,
        }))
    }

    /// A node of this kind with as much in it as it needs.
    pub fn filled(kind: Kind, attrs: &Value) -> Self {
        let content = Match::of(kind).fill(&Fragment::default(), true, 0).unwrap_or_default();
        Self::with(kind, attrs, content)
    }

    pub fn words(text: &str) -> Self {
        Self::text_with(text.to_owned(), Marks::NONE)
    }

    pub fn text_with(text: String, marks: Marks) -> Self {
        Self(Rc::new(Inner {
            kind: Kind::Text,
            attrs: Attrs::default(),
            marks,
            content: Fragment::default(),
            text: Some(text.into()),
        }))
    }

    pub fn kind(&self) -> Kind {
        self.0.kind
    }

    pub fn attrs(&self) -> &Attrs {
        &self.0.attrs
    }

    pub fn marks(&self) -> &Marks {
        &self.0.marks
    }

    pub fn content(&self) -> &Fragment {
        &self.0.content
    }

    /// Nothing for a node that isn't text itself.
    pub fn text(&self) -> Option<&str> {
        self.0.text.as_deref()
    }

    pub fn is_text(&self) -> bool {
        self.0.text.is_some()
    }

    pub fn size(&self) -> usize {
        match &self.0.text {
            Some(text) => text.len(),
            None if self.kind().is_leaf() => 1,
            None => self.content().size() + 2,
        }
    }

    /// Whether it is still the same one, not only an equal one.
    pub fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub fn child(&self, index: usize) -> &Self {
        &self.content().nodes[index]
    }

    pub fn len(&self) -> usize {
        self.content().len()
    }

    pub fn is_empty(&self) -> bool {
        self.content().is_empty()
    }

    fn change(&self, change: impl FnOnce(&mut Inner)) -> Self {
        let Inner { kind, attrs, marks, content, text } = &*self.0;
        let mut inner = Inner {
            kind: *kind,
            attrs: attrs.clone(),
            marks: marks.clone(),
            content: content.clone(),
            text: text.clone(),
        };
        change(&mut inner);
        Self(Rc::new(inner))
    }

    /// The same node around something else.
    pub fn copy(&self, content: Fragment) -> Self {
        self.change(|n| n.content = content)
    }

    pub fn marked(&self, marks: Marks) -> Self {
        if marks == *self.marks() { self.clone() } else { self.change(|n| n.marks = marks) }
    }

    pub fn set(&self, name: &str, value: Value) -> Self {
        self.change(|n| n.attrs = n.attrs.set(name, value))
    }

    /// For text its letters, for others what is in them.
    pub fn cut(&self, from: usize, to: usize) -> Self {
        match self.text() {
            Some(text) if from == 0 && to >= text.len() => self.clone(),
            Some(text) => Self::text_with(text[from..to.min(text.len())].to_owned(), self.marks().clone()),
            None if from == 0 && to >= self.content().size() => self.clone(),
            None => self.copy(self.content().cut(from, to)),
        }
    }

    pub fn slice(&self, from: usize, to: usize) -> Slice {
        if from == to {
            return Slice::default();
        }
        let (start, end) = (self.resolve(from), self.resolve(to));
        let depth = start.shared_depth(to);
        let base = start.start(depth);
        let content = start.node(depth).content().cut(start.pos - base, end.pos - base);
        Slice::new(content, start.depth() - depth, end.depth() - depth)
    }

    pub fn same_markup(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.attrs() == other.attrs() && self.marks() == other.marks()
    }

    /// Whether it is of a kind and has exactly these properties, or the usual ones if
    /// none are given.
    pub fn has_markup(&self, kind: Kind, attrs: &Value) -> bool {
        let same = || {
            if attrs.is_null() {
                *self.attrs() == Attrs::filled(kind.defaults(), attrs)
            } else {
                self.attrs().value() == *attrs
            }
        };
        self.kind() == kind && same()
    }

    /// The node right after a position.
    pub fn node_at(&self, mut pos: usize) -> Option<&Self> {
        let mut node = self;
        loop {
            let (index, offset) = node.content().find(pos);
            node = node.content().get(index)?;
            if offset == pos || node.is_text() {
                return Some(node);
            }
            pos -= offset + 1;
        }
    }

    /// Calls `visit` with every node between two positions, where it begins and what it
    /// is in, and goes into those for which it says so.
    pub fn between<'a>(&'a self, from: usize, to: usize, visit: &mut dyn FnMut(&'a Self, usize, &'a Self) -> bool) {
        self.between_from(from, to, 0, visit);
    }

    fn between_from<'a>(
        &'a self,
        from: usize,
        to: usize,
        start: usize,
        visit: &mut dyn FnMut(&'a Self, usize, &'a Self) -> bool,
    ) {
        let mut at = 0;
        for node in self.content().iter() {
            if at >= to {
                break;
            }
            let end = at + node.size();
            if end > from && visit(node, start + at, self) && !node.content().is_empty() {
                let inner = at + 1;
                node.between_from(
                    from.saturating_sub(inner),
                    node.content().size().min(to.saturating_sub(inner)),
                    start + inner,
                    visit,
                );
            }
            at = end;
        }
    }

    pub fn descendants<'a>(&'a self, visit: &mut dyn FnMut(&'a Self, usize, &'a Self) -> bool) {
        self.between(0, self.content().size(), visit);
    }

    /// The text between two positions, with something between blocks and for nodes without text.
    pub fn text_between(&self, from: usize, to: usize, block: &str, leaf: &dyn Fn(&Self) -> String) -> String {
        let mut out = String::new();
        let mut first = true;
        self.between(from, to, &mut |node, pos, _| {
            let piece = match node.text() {
                Some(text) => text[from.saturating_sub(pos)..text.len().min(to - pos)].to_owned(),
                None if node.kind().is_leaf() => leaf(node),
                None => String::new(),
            };
            let new_block =
                node.kind().is_block() && ((node.kind().is_leaf() && !piece.is_empty()) || node.kind().is_textblock());
            if new_block && !block.is_empty() {
                if first {
                    first = false;
                } else {
                    out.push_str(block);
                }
            }
            out.push_str(&piece);
            true
        });
        out
    }

    pub fn all_text(&self) -> String {
        self.text_between(0, self.content().size(), "", &|_| String::new())
    }

    pub fn has_mark_between(&self, from: usize, to: usize, kind: MarkKind) -> bool {
        let mut found = false;
        self.between(from, to, &mut |node, _, _| {
            found |= node.marks().has(kind);
            !found
        });
        from < to && found
    }

    pub fn match_at(&self, index: usize) -> Match {
        Match::of(self.kind()).through(self.content(), 0, index).expect("its content is as it may be")
    }

    pub fn can_replace(&self, from: usize, to: usize, by: &Fragment, start: usize, end: usize) -> bool {
        let Some(one) = self.match_at(from).through(by, start, end) else { return false };
        let Some(two) = one.through(self.content(), to, self.len()) else { return false };
        two.can_end() && (start..end).all(|i| self.allows_marks(by.nodes[i].marks()))
    }

    pub fn can_replace_all(&self, from: usize, to: usize, by: &Fragment) -> bool {
        self.can_replace(from, to, by, 0, by.len())
    }

    pub fn can_replace_with(&self, from: usize, to: usize, kind: Kind) -> bool {
        let start = self.match_at(from).step(kind);
        start.and_then(|m| m.through(self.content(), to, self.len())).is_some_and(|m| m.can_end())
    }

    pub fn allows_marks(&self, marks: &[Mark]) -> bool {
        marks.iter().all(|mark| self.kind().allows(mark.kind))
    }

    /// Whether everything in it is where it may be.
    pub fn is_valid(&self) -> bool {
        Self::may_hold(self.kind(), self.content()) && self.content().iter().all(Self::is_valid)
    }

    pub fn may_hold(kind: Kind, content: &Fragment) -> bool {
        let fits = Match::of(kind).through(content, 0, content.len()).is_some_and(|m| m.can_end());
        fits && content.iter().all(|node| node.marks().iter().all(|mark| kind.allows(mark.kind)))
    }
}
