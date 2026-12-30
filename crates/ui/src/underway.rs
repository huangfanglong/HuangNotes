//! Texts of a book that are known here, but haven't arrived from another device yet: what is
//! said about them where they are missing, and before a book goes out without them.

use huangnotes_base::api::{self, Result};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::words::number;
use serde_json::json;

/// So many are named. The others are counted.
const NAMED: usize = 5;

fn name(title: &str) -> String {
    if title.is_empty() { "a note without a title".into() } else { format!("“{title}”") }
}

/// What stands in the book where such a text belongs. An empty page would look as if it was lost.
pub fn gap(title: &str) -> String {
    format!("The text of {} is still on its way from your other device.", name(title))
}

fn question(titles: &[String], action: &str) -> Question {
    let (of, text) = match titles {
        [one] => (
            name(one),
            "It is still on its way from your other device. After the next sync it should be here.".to_owned(),
        ),
        _ => {
            let mut names: Vec<String> = titles.iter().take(NAMED).map(|title| name(title)).collect();
            let last = match titles.len() - names.len() {
                0 => names.pop().unwrap_or_default(),
                more => format!("{} more", number(more as u64)),
            };
            let names = names.join(", ");
            (
                format!("{} notes", number(titles.len() as u64)),
                format!(
                    "Still on their way from your other device: {names} and {last}. After the next sync they should \
                     be here."
                ),
            )
        }
    };
    // Whoever exports a book doesn't expect it.
    Question::new(format!("{action} without the text of {of}?"), action).text(text).careful()
}

/// Whether a note or a book can go out: all of it is here, or the user wants it as it is.
pub async fn agreed(id: &str, action: &str) -> Result<bool> {
    let titles: Vec<String> = api::call("book.underway", json!({ "id": id })).await?;
    Ok(titles.is_empty() || question(&titles, action).confirm().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_named() {
        let ask = |titles: &[&str]| {
            let question = question(&titles.iter().map(|title| (*title).to_owned()).collect::<Vec<_>>(), "Export");
            (question.title, question.text.unwrap())
        };
        assert_eq!(ask(&["Dusk"]).0, "Export without the text of “Dusk”?");
        let (title, text) = ask(&["Dawn", ""]);
        assert_eq!(title, "Export without the text of 2 notes?");
        assert!(text.contains(": “Dawn” and a note without a title. After"), "{text}");
        let (_, text) = ask(&["1", "2", "3", "4", "5", "6", "7"]);
        assert!(text.contains(": “1”, “2”, “3”, “4”, “5” and 2 more. After"), "{text}");
    }
}
