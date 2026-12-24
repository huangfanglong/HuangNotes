//! A small HTML tree. `html5ever` repairs the markup, so any input gives one.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use html5ever::buffer_queue::BufferQueue;
use html5ever::interface::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    EndTag, StartTag, Tag, TagToken, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use html5ever::{Attribute, QualName, TokenizerResult, local_name, ns};

/// Elements nested deeper are closed at once. The parser looks through the
/// open elements for most tags, so without a limit a file of nothing but
/// `<div>` would keep it busy for hours.
const MAX_DEPTH: usize = 400;

pub(crate) type Id = usize;

pub(crate) struct Dom {
    nodes: Vec<Node>,
}

struct Node {
    parent: Option<Id>,
    children: Vec<Id>,
    depth: usize,
    data: Data,
}

enum Data {
    /// The document itself, a comment.
    Other,
    Text(StrTendril),
    Element(Rc<QualName>, Vec<Attribute>),
}

impl Dom {
    /// With `xhtml`, `<title/>` is an empty element and CDATA is text.
    pub fn parse(text: &str, xhtml: bool) -> Self {
        let options = TreeBuilderOpts { scripting_enabled: false, drop_doctype: true, ..TreeBuilderOpts::default() };
        let filter = Filter { builder: TreeBuilder::new(Sink::new(), options), xhtml };
        let tokenizer = Tokenizer::new(filter, TokenizerOpts::default());
        let input = BufferQueue::default();
        input.push_back(StrTendril::from(text));
        while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
        tokenizer.end();
        Dom { nodes: tokenizer.sink.builder.sink.nodes.into_inner() }
    }

    pub const ROOT: Id = 0;

    pub fn children(&self, id: Id) -> &[Id] {
        &self.nodes[id].children
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.nodes[id].parent
    }

    /// The name of an element, or an empty string for anything else.
    pub fn name(&self, id: Id) -> &str {
        match &self.nodes[id].data {
            Data::Element(name, _) => &name.local,
            _ => "",
        }
    }

    pub fn text(&self, id: Id) -> Option<&str> {
        match &self.nodes[id].data {
            Data::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn attr(&self, id: Id, name: &str) -> Option<&str> {
        let Data::Element(_, attrs) = &self.nodes[id].data else { return None };
        attrs.iter().find(|attr| &*attr.name.local == name).map(|attr| &*attr.value)
    }

    pub fn has_class(&self, id: Id, wanted: impl Fn(&str) -> bool) -> bool {
        self.attr(id, "class").is_some_and(|class| class.split_ascii_whitespace().any(wanted))
    }

    /// Everything inside an element, in document order.
    pub fn descendants(&self, id: Id) -> impl Iterator<Item = Id> {
        let mut stack: Vec<Id> = self.children(id).iter().rev().copied().collect();
        std::iter::from_fn(move || {
            let next = stack.pop()?;
            stack.extend(self.children(next).iter().rev());
            Some(next)
        })
    }

    pub fn find(&self, id: Id, name: &str) -> Option<Id> {
        self.descendants(id).find(|&inner| self.name(inner) == name)
    }

    /// The text inside an element as it stands in the source.
    pub fn content(&self, id: Id) -> String {
        self.descendants(id).filter_map(|inner| self.text(inner)).collect()
    }
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "embed"
            | "frame"
            | "hr"
            | "image"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Stands between the tokenizer and the tree builder, to close elements that
/// HTML would leave open.
struct Filter {
    builder: TreeBuilder<Handle, Sink>,
    xhtml: bool,
}

impl TokenSink for Filter {
    type Handle = Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Handle> {
        let tag = match &token {
            TagToken(tag) => Some((tag.kind, tag.name.clone(), tag.self_closing)),
            _ => None,
        };
        if let Some((EndTag, name, _)) = &tag
            && self.xhtml
            && is_void(name)
        {
            // HTML reads `<br></br>` as two line breaks.
            return TokenSinkResult::Continue;
        }
        let foreign = self.builder.adjusted_current_node_present_but_not_in_html_namespace();
        let result = self.builder.process_token(token, line);
        let Some((StartTag, name, self_closing)) = tag else { return result };
        let too_deep = self.builder.sink.depth.get() > MAX_DEPTH;
        if !(too_deep || self.xhtml && self_closing) || foreign || is_void(&name) || matches!(&*name, "svg" | "math") {
            return result;
        }
        let end = Tag { kind: EndTag, name, self_closing: false, attrs: Vec::new(), had_duplicate_attributes: false };
        let _ = self.builder.process_token(TagToken(end), line);
        TokenSinkResult::Continue
    }

    fn end(&self) {
        self.builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.xhtml || self.builder.adjusted_current_node_present_but_not_in_html_namespace()
    }
}

#[derive(Clone)]
struct Handle {
    id: Id,
    name: Rc<QualName>,
}

struct Sink {
    nodes: RefCell<Vec<Node>>,
    /// Depth of the element that was added last.
    depth: Cell<usize>,
    /// Stands in for the names of nodes that have none.
    unnamed: Rc<QualName>,
}

impl Sink {
    fn new() -> Self {
        let sink = Self {
            nodes: RefCell::new(Vec::new()),
            depth: Cell::new(0),
            unnamed: Rc::new(QualName::new(None, ns!(), local_name!(""))),
        };
        sink.add(Data::Other);
        sink
    }

    fn add(&self, data: Data) -> Id {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node { parent: None, children: Vec::new(), depth: 0, data });
        nodes.len() - 1
    }

    fn unnamed(&self, id: Id) -> Handle {
        Handle { id, name: self.unnamed.clone() }
    }

    fn detach(&self, id: Id) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[id].parent.take() {
            nodes[parent].children.retain(|&child| child != id);
        }
    }

    /// Inserts before the child `sibling` or, without one, at the end.
    fn insert(&self, parent: Id, sibling: Option<Id>, child: NodeOrText<Handle>) {
        let place = |nodes: &[Node]| {
            let children = &nodes[parent].children;
            sibling.and_then(|sibling| children.iter().rposition(|&child| child == sibling)).unwrap_or(children.len())
        };
        let id = match child {
            NodeOrText::AppendNode(handle) => {
                self.detach(handle.id);
                handle.id
            }
            NodeOrText::AppendText(text) => {
                let mut nodes = self.nodes.borrow_mut();
                let before = place(&nodes).checked_sub(1).map(|i| nodes[parent].children[i]);
                if let Some(before) = before
                    && let Data::Text(old) = &mut nodes[before].data
                {
                    old.push_tendril(&text);
                    return;
                }
                drop(nodes);
                self.add(Data::Text(text))
            }
        };
        let mut nodes = self.nodes.borrow_mut();
        let at = place(&nodes);
        let depth = nodes[parent].depth + 1;
        nodes[parent].children.insert(at, id);
        nodes[id].parent = Some(parent);
        nodes[id].depth = depth;
        if matches!(nodes[id].data, Data::Element(..)) {
            self.depth.set(depth);
        }
    }
}

impl TreeSink for Sink {
    type Handle = Handle;
    type Output = Self;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Self {
        self
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> Handle {
        self.unnamed(Dom::ROOT)
    }

    fn elem_name<'a>(&'a self, target: &'a Handle) -> &'a QualName {
        &target.name
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, _: ElementFlags) -> Handle {
        let name = Rc::new(name);
        Handle { id: self.add(Data::Element(name.clone(), attrs)), name }
    }

    fn create_comment(&self, _: StrTendril) -> Handle {
        self.unnamed(self.add(Data::Other))
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> Handle {
        self.unnamed(self.add(Data::Other))
    }

    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        self.insert(parent.id, None, child);
    }

    fn append_based_on_parent_node(&self, element: &Handle, previous: &Handle, child: NodeOrText<Handle>) {
        if self.nodes.borrow()[element.id].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &Handle) -> Handle {
        target.clone()
    }

    fn same_node(&self, a: &Handle, b: &Handle) -> bool {
        a.id == b.id
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Handle, child: NodeOrText<Handle>) {
        let parent = self.nodes.borrow()[sibling.id].parent;
        if let Some(parent) = parent {
            self.insert(parent, Some(sibling.id), child);
        }
    }

    fn add_attrs_if_missing(&self, target: &Handle, attrs: Vec<Attribute>) {
        if let Data::Element(_, old) = &mut self.nodes.borrow_mut()[target.id].data {
            for attr in attrs {
                if !old.iter().any(|known| known.name == attr.name) {
                    old.push(attr);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Handle) {
        self.detach(target.id);
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes[node.id].children);
        for &child in &children {
            nodes[child].parent = Some(new_parent.id);
        }
        nodes[new_parent.id].children.extend(children);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(dom: &Dom, id: Id) -> String {
        match dom.text(id) {
            Some(text) => text.to_owned(),
            None => {
                let inner: String = dom.children(id).iter().map(|&c| outline(dom, c)).collect();
                if dom.name(id).is_empty() { inner } else { format!("{}[{inner}]", dom.name(id)) }
            }
        }
    }

    #[test]
    fn repairs_markup() {
        let dom = Dom::parse("<p>a<b>b<i>c</b>d</i><p>e<ul><li>f<li>g</ul>", false);
        let body = dom.find(Dom::ROOT, "body").unwrap();
        assert_eq!(outline(&dom, body), "body[p[ab[bi[c]]i[d]]p[e]ul[li[f]li[g]]]");
    }

    #[test]
    fn reads_xhtml() {
        let page = "<html><head><title/><style/></head><body><a id=\"x\"/><p>a<br></br>b</p>\
                    <![CDATA[1 < 2]]></body></html>";
        let dom = Dom::parse(page, true);
        let body = dom.find(Dom::ROOT, "body").unwrap();
        assert_eq!(outline(&dom, body), "body[a[]p[abr[]b]1 < 2]");
    }

    #[test]
    fn limits_depth() {
        let dom = Dom::parse(&"<div>".repeat(5_000), false);
        assert!(dom.nodes.iter().all(|node| node.depth <= MAX_DEPTH + 1));
    }
}
