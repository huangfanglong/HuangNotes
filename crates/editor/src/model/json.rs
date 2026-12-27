//! Documents as notes store them.

use serde_json::{Map, Value, json};

use super::{Attrs, Fragment, Kind, Mark, MarkKind, Marks, Node, Slice};

/// Something in a document that this version doesn't know. The note must be left as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown(pub String);

impl Node {
    pub fn read(value: &Value) -> Result<Self, Unknown> {
        let node = Self::read_any(value)?;
        if node.is_valid() { Ok(node) } else { Err(Unknown("an order of parts".into())) }
    }

    fn read_any(value: &Value) -> Result<Self, Unknown> {
        let name = value["type"].as_str().unwrap_or_default();
        let kind = Kind::read(name).ok_or_else(|| Unknown(name.into()))?;
        let marks = value["marks"].as_array().into_iter().flatten().map(read_mark).collect::<Result<Vec<_>, _>>()?;
        let marks = marks.iter().fold(Marks::NONE, |all, mark| all.add(mark));
        if kind == Kind::Text {
            return match value["text"].as_str() {
                Some(text) if !text.is_empty() => Ok(Self::text_with(text.into(), marks)),
                _ => Err(Unknown("a text without letters".into())),
            };
        }
        let content =
            value["content"].as_array().into_iter().flatten().map(Self::read_any).collect::<Result<Vec<_>, _>>()?;
        Ok(Self::with(kind, &value["attrs"], Fragment::from(content)).marked(marks))
    }

    pub fn write(&self) -> Value {
        let mut out = Map::new();
        out.insert("type".into(), self.kind().name().into());
        put_attrs(&mut out, self.attrs());
        if !self.is_empty() {
            out.insert("content".into(), self.content().iter().map(Self::write).collect());
        }
        if !self.marks().is_empty() {
            out.insert("marks".into(), self.marks().iter().map(write_mark).collect());
        }
        if let Some(text) = self.text() {
            out.insert("text".into(), text.into());
        }
        Value::Object(out)
    }
}

impl Slice {
    /// A copied piece. What is open at its edges can lack parts, so this isn't checked.
    pub fn read(value: &Value) -> Result<Self, Unknown> {
        let nodes =
            value["content"].as_array().into_iter().flatten().map(Node::read_any).collect::<Result<Vec<_>, _>>()?;
        let open = |name: &str| value[name].as_u64().unwrap_or(0) as usize;
        let slice = Self::new(nodes.into(), open("openStart"), open("openEnd"));
        let most = Self::open(slice.content.clone(), true);
        let fits = slice.open_start <= most.open_start && slice.open_end <= most.open_end;
        if fits { Ok(slice) } else { Err(Unknown("an open piece".into())) }
    }

    pub fn write(&self) -> Value {
        let content: Vec<Value> = self.content.iter().map(Node::write).collect();
        json!({ "content": content, "openStart": self.open_start, "openEnd": self.open_end })
    }
}

fn put_attrs(out: &mut Map<String, Value>, attrs: &Attrs) {
    if !attrs.is_none() {
        out.insert("attrs".into(), attrs.value());
    }
}

fn read_mark(value: &Value) -> Result<Mark, Unknown> {
    let name = value["type"].as_str().unwrap_or_default();
    let kind = MarkKind::read(name).ok_or_else(|| Unknown(name.into()))?;
    Ok(Mark::with(kind, &value["attrs"]))
}

fn write_mark(mark: &Mark) -> Value {
    let mut out = Map::new();
    out.insert("type".into(), mark.kind.name().into());
    put_attrs(&mut out, &mark.attrs);
    Value::Object(out)
}
