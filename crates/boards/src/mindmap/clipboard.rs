//! The branch copied last. As text it would lose colours, links and line breaks.

use std::cell::RefCell;
use std::rc::Rc;

use super::model::Topic;
use super::outline::{from_outline, to_outline};

#[derive(Default)]
struct Kept {
    topic: Option<Rc<Topic>>,
    text: String,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

/// Remembers a branch and returns it as text for other programs.
pub fn keep(topic: &Rc<Topic>) -> String {
    let text = to_outline(topic);
    KEPT.set(Kept { topic: Some(topic.clone()), text: text.clone() });
    text
}

/// The branch copied last, if there is one.
pub fn kept() -> Option<Rc<Topic>> {
    KEPT.with_borrow(|kept| kept.topic.clone())
}

/// Windows changes line ends on the way through its clipboard.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_owned()
}

/// The copied branch if this is its text, or what the text says.
pub fn topics_from(text: &str) -> Vec<Rc<Topic>> {
    let same = KEPT.with_borrow(|kept| !kept.text.is_empty() && plain(text) == plain(&kept.text));
    match kept().filter(|_| same) {
        Some(topic) => vec![topic],
        None => from_outline(text).into_iter().map(Rc::new).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_branch_comes_back_whole_and_other_text_as_it_reads() {
        let inside = Rc::new(Topic { color: Some(2), ..Topic::new("The pier\nat night") });
        let branch = Rc::new(Topic { children: vec![inside], ..Topic::new("Harbour") });
        let text = keep(&branch);
        assert_eq!(text, "Harbour\n\tThe pier at night");
        assert!(Rc::ptr_eq(&topics_from("Harbour\r\n\tThe pier at night\r\n")[0], &branch));
        assert_eq!(topics_from("Harbour")[0].children.len(), 0);
    }
}
