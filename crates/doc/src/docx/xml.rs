//! A small XML tree. Names go without their prefix: where these formats are
//! read, no two elements or attributes differ in it alone.

use std::borrow::Cow;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use crate::FormatError;

/// Deeper than any program writes, and shallow enough to walk with functions
/// that call themselves.
const MAX_DEPTH: usize = 200;

pub(crate) struct Element<'a> {
    tag: BytesStart<'a>,
    children: Vec<Node<'a>>,
}

enum Node<'a> {
    Element(Element<'a>),
    Text(Cow<'a, str>),
}

/// Reads one part. Entities other than the five of XML stand for nothing, and
/// nothing is ever fetched.
pub(crate) fn parse<'a>(text: &'a str, part: &str) -> Result<Element<'a>, FormatError> {
    tree(text).ok_or_else(|| FormatError::Damaged(part.to_owned()))
}

fn tree(text: &str) -> Option<Element<'_>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().allow_dangling_amp = true;
    let mut open: Vec<Element> = Vec::new();
    loop {
        let closed = match reader.read_event().ok()? {
            Event::Start(tag) => {
                if open.len() == MAX_DEPTH {
                    return None;
                }
                open.push(Element { tag, children: Vec::new() });
                continue;
            }
            Event::Empty(tag) => Element { tag, children: Vec::new() },
            Event::End(_) => open.pop()?,
            event => {
                let text = match event {
                    Event::Text(text) => text.xml10_content(),
                    Event::CData(text) => text.xml10_content(),
                    Event::GeneralRef(name) => match name.resolve_char_ref() {
                        Ok(Some(c)) => c.to_string().into(),
                        _ => quick_xml::escape::resolve_xml_entity(&name).unwrap_or("").into(),
                    },
                    Event::Eof => return None,
                    _ => continue,
                };
                if let Some(parent) = open.last_mut() {
                    parent.children.push(Node::Text(text));
                }
                continue;
            }
        };
        match open.last_mut() {
            Some(parent) => parent.children.push(Node::Element(closed)),
            None => return Some(closed),
        }
    }
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl<'a> Element<'a> {
    pub fn name(&self) -> &str {
        local(self.tag.name().0)
    }

    pub fn attr(&self, name: &str) -> Option<String> {
        let mut attributes = self.tag.attributes();
        let attributes = attributes.with_checks(false).flatten();
        let mut found = attributes.filter(|attribute| local(attribute.key.0) == name);
        found.next()?.normalized_value(XmlVersion::Implicit1_0).ok().map(Cow::into_owned)
    }

    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Element<'a>> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element<'a>> {
        self.elements().find(|child| child.name() == name)
    }

    /// The first element of a name at any depth.
    pub fn find(&self, name: &str) -> Option<&Element<'a>> {
        self.elements().find_map(|child| if child.name() == name { Some(child) } else { child.find(name) })
    }

    /// The text directly inside.
    pub fn text(&self) -> String {
        let pieces = self.children.iter().filter_map(|child| match child {
            Node::Text(text) => Some(text.as_ref()),
            Node::Element(_) => None,
        });
        pieces.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_attributes_and_text() {
        let text = "<?xml version='1.0'?><!DOCTYPE a [<!ENTITY x SYSTEM 'file:///etc/passwd'>]>\
                    <w:a><w:b w:val='1 &amp; 2' x='y'/><c>a &lt;&#x4e2d;&x; b<![CDATA[<d>]]></c></w:a>";
        let root = parse(text, "x").unwrap();
        assert_eq!(root.name(), "a");
        assert_eq!(root.child("b").unwrap().attr("val").as_deref(), Some("1 & 2"));
        assert_eq!(root.find("c").unwrap().text(), "a <中 b<d>");
    }

    #[test]
    fn refuses_what_is_broken() {
        for text in ["", "<a>", "<a><b></a>", "text", "<a", &"<a>".repeat(100_000)] {
            assert!(parse(text, "x").is_err());
        }
    }
}
