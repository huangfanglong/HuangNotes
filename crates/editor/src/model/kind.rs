//! The kinds of nodes and marks, and what is special about each.

use serde_json::Value;

/// In the order in which they were declared, which decides what is tried first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Paragraph,
    Blockquote,
    BulletList,
    Doc,
    HardBreak,
    Heading,
    ListItem,
    OrderedList,
    Text,
    HorizontalRule,
    CodeBlock,
    TaskList,
    TaskItem,
    Table,
    TableCell,
    TableHeader,
    TableRow,
    Figure,
    Footnote,
    NoteEmbed,
}

use Kind::*;

/// Everything that can stand in a document by itself.
pub(super) const BLOCKS: [Kind; 11] = [
    Paragraph,
    Blockquote,
    BulletList,
    Heading,
    OrderedList,
    HorizontalRule,
    CodeBlock,
    TaskList,
    Table,
    Figure,
    NoteEmbed,
];
pub(super) const INLINE: [Kind; 3] = [HardBreak, Text, Footnote];

impl Kind {
    pub const ALL: [Self; 20] = [
        Paragraph,
        Blockquote,
        BulletList,
        Doc,
        HardBreak,
        Heading,
        ListItem,
        OrderedList,
        Text,
        HorizontalRule,
        CodeBlock,
        TaskList,
        TaskItem,
        Table,
        TableCell,
        TableHeader,
        TableRow,
        Figure,
        Footnote,
        NoteEmbed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Paragraph => "paragraph",
            Blockquote => "blockquote",
            BulletList => "bulletList",
            Doc => "doc",
            HardBreak => "hardBreak",
            Heading => "heading",
            ListItem => "listItem",
            OrderedList => "orderedList",
            Text => "text",
            HorizontalRule => "horizontalRule",
            CodeBlock => "codeBlock",
            TaskList => "taskList",
            TaskItem => "taskItem",
            Table => "table",
            TableCell => "tableCell",
            TableHeader => "tableHeader",
            TableRow => "tableRow",
            Figure => "figure",
            Footnote => "footnote",
            NoteEmbed => "noteEmbed",
        }
    }

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Its properties as they are if nothing is said.
    pub fn defaults(self) -> Value {
        huangnotes_doc::defaults(self.name())
    }

    /// Of some properties those that a node of this kind has.
    pub fn known(self, attrs: &Value) -> Value {
        let mut all = self.defaults();
        if let (Value::Object(all), Value::Object(given)) = (&mut all, attrs) {
            all.iter_mut().for_each(|(name, value)| value.clone_from(given.get(name).unwrap_or(&value.clone())));
        }
        all
    }

    pub fn is_inline(self) -> bool {
        INLINE.contains(&self)
    }

    pub fn is_block(self) -> bool {
        !self.is_inline()
    }

    /// Has text and what goes along with it, but no blocks.
    pub fn is_textblock(self) -> bool {
        matches!(self, Paragraph | Heading | CodeBlock | Figure)
    }

    /// Can hold nothing.
    pub fn is_leaf(self) -> bool {
        matches!(self, HardBreak | Text | HorizontalRule | Footnote | NoteEmbed)
    }

    /// Stays when other text is put over all of it.
    pub fn is_defining(self) -> bool {
        matches!(self, Blockquote | Heading | ListItem | CodeBlock | TaskItem)
    }

    /// Nothing reaches across its edges, such as a deletion that began outside.
    pub fn is_isolating(self) -> bool {
        matches!(self, Table | TableCell | TableHeader | Figure)
    }

    /// Whether all of it can be selected at once.
    pub fn is_selectable(self) -> bool {
        !matches!(self, HardBreak | Text)
    }

    pub fn is_list(self) -> bool {
        matches!(self, BulletList | OrderedList | TaskList)
    }

    pub fn is_item(self) -> bool {
        matches!(self, ListItem | TaskItem)
    }

    pub fn is_cell(self) -> bool {
        matches!(self, TableCell | TableHeader)
    }

    /// Whether text directly in it can have this mark.
    pub fn allows(self, mark: MarkKind) -> bool {
        match self {
            Paragraph | Heading => true,
            Figure => !matches!(mark, MarkKind::Code | MarkKind::Strike | MarkKind::Highlight | MarkKind::Comment),
            _ => false,
        }
    }
}

/// In the order in which the marks of a text are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MarkKind {
    Link,
    Bold,
    Code,
    Italic,
    Strike,
    Underline,
    Highlight,
    Subscript,
    Superscript,
    Comment,
    Ruby,
}

impl MarkKind {
    pub const ALL: [Self; 11] = [
        Self::Link,
        Self::Bold,
        Self::Code,
        Self::Italic,
        Self::Strike,
        Self::Underline,
        Self::Highlight,
        Self::Subscript,
        Self::Superscript,
        Self::Comment,
        Self::Ruby,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Bold => "bold",
            Self::Code => "code",
            Self::Italic => "italic",
            Self::Strike => "strike",
            Self::Underline => "underline",
            Self::Highlight => "highlight",
            Self::Subscript => "subscript",
            Self::Superscript => "superscript",
            Self::Comment => "comment",
            Self::Ruby => "ruby",
        }
    }

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub fn defaults(self) -> Value {
        huangnotes_doc::defaults(self.name())
    }

    /// Whether what is written at its end gets it, too.
    pub fn is_inclusive(self) -> bool {
        !matches!(self, Self::Comment | Self::Ruby)
    }

    /// Whether a text with this mark can't have the other one as well.
    pub fn excludes(self, other: Self) -> bool {
        match self {
            // Several comments can lie on the same words.
            Self::Comment => false,
            Self::Code => true,
            _ => self == other,
        }
    }
}
