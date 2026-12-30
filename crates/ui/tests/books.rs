//! Books: making one, its page, its chapters, reading it through, and finding words in it.
mod common;

use common::*;
use huangnotes_base::types::{Changes, Event};
use huangnotes_ui::reader::Reader;
use huangnotes_ui::state::settings::settings;
use huangnotes_ui::state::workspace::{View, workspace};
use rune::speech::{FakeSpeech, Speech, SpeechVoice};
use serde_json::{Value, json};

/// A book with three chapters, a scene in the second, and a shelf with one note.
fn desk() -> (Desk, [String; 7]) {
    let mut ids: [String; 7] = Default::default();
    let mut desk = Desk::sized((1320.0, 1500.0), |core| {
        let book = core.note("root", "book", "The Salt Road", json!({ "author": "H. F. Long", "subtitle": "A novel" }));
        let one = core.text(&book, "Chapter 1", &["The river was low.", "Mai looked at the river."]);
        let two = core.text(&book, "Chapter 2", &["Salt on the river."]);
        let scene = core.text(&two, "At night", &["No river here, only rain."]);
        let three = core.text(&book, "Chapter 3", &["Rain."]);
        let shelf = core.note(&book, "text", "Story notes", json!({ "include": false, "icon": "archive" }));
        let people = core.note(&shelf, "text", "People", json!({ "icon": "users" }));
        core.text(&people, "Mai", &["Twenty-six."]);
        ids = [book, one, two, scene, three, shelf, people];
    });
    desk.open(&ids[0]);
    (desk, ids)
}

fn note(desk: &Desk) -> Option<String> {
    workspace(desk.state()).note().map(str::to_owned)
}

fn meta(desk: &Desk, id: &str) -> Value {
    desk.core.get(id)["meta"].clone()
}

#[test]
fn a_new_book_has_a_first_chapter_and_a_shelf() {
    let mut desk = Desk::new(|core| {
        core.note("root", "book", "Another", json!({ "color": "pine" }));
        core.run("setting.set", json!({ "key": "author", "value": "H. F. Long" })).unwrap();
    });
    desk.menu("add", &["Book"]);
    // Whoever wrote the last one probably writes this one too.
    assert_eq!(desk.value("book-author-name"), "H. F. Long");
    desk.write("The Salt Road");
    desk.click("cloth-clay");
    desk.click("book-create");
    assert!(!desk.has("new-book"));
    let book =
        desk.core.run("tree.children", json!({ "parent": "root" })).unwrap()[1]["id"].as_str().unwrap().to_owned();
    assert_eq!(desk.core.inside(&book), ["Chapter 1", "Story notes"]);
    assert_eq!((&meta(&desk, &book)["color"], &meta(&desk, &book)["author"]), (&json!("clay"), &json!("H. F. Long")));
    assert_eq!(desk.tabs(), ["Chapter 1*"]);
}

#[test]
fn a_new_book_takes_a_colour_that_none_has_and_can_do_without_a_shelf() {
    let mut desk = Desk::new(|core| drop(core.note("root", "book", "Another", json!({ "color": "pine" }))));
    desk.press("Mod+K");
    desk.write("New book");
    desk.press("Enter");
    desk.click("book-shelf");
    desk.press("Tab");
    desk.click("book-title");
    desk.press("Enter");
    let book = desk.core.run("tree.children", json!({ "parent": "root" })).unwrap()[1].clone();
    assert_eq!((&book["title"], &book["color"]), (&json!("Untitled book"), &json!("ink")));
    assert_eq!(desk.core.inside(book["id"].as_str().unwrap()), ["Chapter 1"]);
}

#[test]
fn whoever_thinks_better_of_a_new_book_has_none() {
    let mut desk = Desk::new(|_| {});
    for leave in ["click", "press"] {
        desk.press("Mod+K");
        desk.write("New book");
        desk.press("Enter");
        assert!(desk.has("book-title"));
        if leave == "click" {
            desk.click("book-cancel")
        } else {
            desk.press("Escape")
        }
        assert!(!desk.has("book-title") && desk.core.inside("root").is_empty());
    }
}

#[test]
fn a_book_without_chapters_offers_the_first_one() {
    let mut book = String::new();
    let mut desk = Desk::new(|core| book = core.note("root", "book", "The Salt Road", json!({})));
    desk.open(&book);
    desk.click("first-chapter");
    assert_eq!(desk.core.inside(&book), ["Chapter 1"]);
}

#[test]
fn the_page_of_a_book_shows_how_it_is_getting_on() {
    let (mut desk, [book, one, _, scene, three, ..]) = desk();
    assert!(desk.shows("19 words, 1 page, 3 chapters"), "{}", desk.words());
    desk.click("book-goal");
    desk.write("1,000 words");
    desk.press("Enter");
    assert_eq!(meta(&desk, &book)["goal"], 1000);
    assert!(desk.shows("981 to go"), "{}", desk.words());
    desk.click("book-author");
    desk.press("Mod+A");
    desk.write("Somebody Else");
    desk.press("Tab");
    assert_eq!(meta(&desk, &book)["author"], "Somebody Else");
    desk.menu(&format!("chapter-status-{one}"), &["Revised"]);
    assert_eq!(meta(&desk, &one)["status"], "revised");
    desk.click(&format!("synopsis-{scene}"));
    desk.write("It rains.");
    desk.press("Tab");
    assert_eq!(meta(&desk, &scene)["synopsis"], "It rains.");
    assert!(desk.shows("Words a day") && desk.shows("Beside the manuscript") && desk.shows("People"));
    // Where writing went on last.
    desk.click("continue");
    assert_eq!(note(&desk), Some(three));
}

#[test]
fn chapters_are_added_and_moved() {
    let (mut desk, [book, one, two, scene, three, ..]) = desk();
    desk.click("add-chapter");
    assert_eq!(desk.tabs(), ["Chapter 4*"]);
    assert_eq!(desk.core.inside(&book), ["Chapter 1", "Chapter 2", "Chapter 3", "Chapter 4", "Story notes"]);
    desk.open(&book);
    desk.menu(&format!("chapter-more-{three}"), &["Move up"]);
    assert_eq!(desk.core.inside(&book)[..3], ["Chapter 1", "Chapter 3", "Chapter 2"]);
    desk.rt.focus_by_role("button", "Chapter 1");
    desk.press("Alt+ArrowDown");
    assert_eq!(desk.core.inside(&book)[..3], ["Chapter 3", "Chapter 1", "Chapter 2"]);
    let (from, to) = (desk.middle(&format!("chapter-row-{two}")), desk.middle(&format!("chapter-row-{three}")));
    desk.drag((from.0 + 330.0, from.1), (to.0 + 330.0, to.1));
    assert_eq!(desk.core.inside(&book)[..3], ["Chapter 2", "Chapter 3", "Chapter 1"]);
    desk.menu(&format!("chapter-more-{scene}"), &["Keep out of the manuscript"]);
    assert_eq!(meta(&desk, &scene)["include"], false);
    desk.menu(&format!("chapter-more-{one}"), &["New scene inside"]);
    assert_eq!(desk.core.inside(&one).len(), 1);
    desk.open(&book);
    desk.menu(&format!("chapter-more-{one}"), &["Move to trash"]);
    assert_eq!(desk.core.get(&one)["trashed"], true);
}

#[test]
fn what_is_beside_the_manuscript_opens_and_grows() {
    let (mut desk, [book, .., shelf, people]) = desk();
    let mai =
        desk.core.run("tree.children", json!({ "parent": people })).unwrap()[0]["id"].as_str().unwrap().to_owned();
    desk.click(&format!("beside-{mai}"));
    assert_eq!(note(&desk), Some(mai));
    desk.open(&book);
    desk.click(&format!("shelf-add-{people}"));
    assert_eq!(desk.core.inside(&people).len(), 2);
    desk.open(&book);
    desk.click(&format!("shelf-{people}"));
    assert_eq!(note(&desk), Some(people));
    assert!(!desk.core.inside(&shelf).is_empty());
}

#[test]
fn the_details_of_a_book_are_kept() {
    let (mut desk, [book, ..]) = desk();
    desk.click("book-details");
    for (key, words) in [("subtitle", "A story"), ("description", "Salt and rain."), ("sceneBreak", "")] {
        desk.click(key);
        desk.press("Mod+A");
        desk.press("Delete");
        desk.write(words);
        desk.press("Tab");
    }
    desk.menu("language", &["Tiếng Việt"]);
    desk.menu("parts", &["Parts, with chapters inside"]);
    desk.click("cloth-sage");
    let kept = meta(&desk, &book);
    assert_eq!(
        (&kept["subtitle"], &kept["description"], &kept["sceneBreak"]),
        (&json!("A story"), &json!("Salt and rain."), &json!(""))
    );
    assert_eq!((&kept["language"], &kept["parts"], &kept["color"]), (&json!("vi"), &json!(true), &json!("sage")));
}

#[test]
fn a_book_gets_a_picture_as_its_cover() {
    let (mut desk, [book, ..]) = desk();
    let picture = desk.dir.path().join("cover.png");
    std::fs::write(&picture, png()).unwrap();
    desk.click("book-cover");
    assert!(desk.rt.file_dialog().is_some());
    desk.rt.resolve_file_dialog(Some(picture)).unwrap();
    desk.settle();
    assert_eq!(meta(&desk, &book)["cover"].as_str().unwrap().len(), 64);
    desk.menu("book-cover", &["Remove the picture"]);
    assert!(meta(&desk, &book).get("cover").is_none());
}

/// One grey dot.
fn png() -> Vec<u8> {
    let hex = "89504e470d0a1a0a0000000d49484452000000010000000108000000003a7e9b550000000a49444154789c63680000008200817\
               7cd72b60000000049454e44ae426082";
    let hex: Vec<u8> = hex.bytes().filter(u8::is_ascii_hexdigit).collect();
    hex.chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

#[test]
fn chapters_of_the_book_are_above_their_text() {
    let (mut desk, [_, one, two, ..]) = desk();
    desk.click(&format!("chapter-open-{one}"));
    assert_eq!(note(&desk), Some(one.clone()));
    assert!(desk.shows("Book 19 words, 1 page"), "{}", desk.words());
    let status = desk
        .rt
        .elements()
        .into_iter()
        .find_map(|e| e.key.filter(|key| key.starts_with("status-") && key != "status-line"));
    desk.menu(&status.unwrap(), &["First draft"]);
    assert_eq!(meta(&desk, &one)["status"], "draft");
    desk.click(&format!("chapter-{two}"));
    assert_eq!(note(&desk), Some(two));
}

#[test]
fn a_book_is_read_from_beginning_to_end() {
    let (mut desk, [book, _, two, ..]) = desk();
    desk.click("read-book");
    assert_eq!(workspace(desk.state()).pane().view, View::Read(book));
    let words = desk.words();
    let order = [
        "The Salt Road",
        "A novel",
        "H. F. Long",
        "Chapter 1",
        "The river was low.",
        "Chapter 2",
        "Salt on the river.",
        "* * *",
        "No river here",
        "Chapter 3",
    ];
    let mut at = words.rfind("A novel").unwrap() - 20;
    for part in order {
        at += words[at..].find(part).unwrap_or_else(|| panic!("{part} isn't where it belongs in\n{words}"));
    }
    // What is beside the manuscript isn't printed.
    assert!(!words.contains("Twenty-six."));
    // The strip above leads to a chapter, and the pencil beside its title to its note.
    let height = |desk: &Desk| desk.middle(&format!("edit-{two}")).1;
    let before = height(&desk);
    desk.click(&format!("chapter-{two}"));
    assert!(height(&desk) < before);
    desk.click(&format!("edit-{two}"));
    assert_eq!(note(&desk), Some(two));
}

/// A second of silence.
fn wav() -> Vec<u8> {
    let (rate, size) = (8000u32, 8000u32);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend([16, 0, 0, 0, 1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend([1, 0, 8, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(vec![128; size as usize]);
    out
}

/// The places of all elements whose name ends so.
fn places(desk: &Desk, end: &str) -> Vec<[f32; 4]> {
    let all = desk.rt.elements().into_iter();
    all.filter(|one| one.key.as_deref().is_some_and(|key| key.ends_with(end))).map(|one| one.rect).collect()
}

#[test]
fn a_book_that_is_read_has_its_pictures_and_plays_its_sound() {
    let (mut desk, [_, one, two, ..]) = desk();
    let (picture, sound) = (desk.core.store_now("mai.png", png()).hash, desk.core.store_now("sea.wav", wav()).hash);
    let words = |text: &str| {
        json!({ "type": "paragraph", "content": [{ "type": "text", "text": text },
        { "type": "footnote", "attrs": { "text": "A note." } }] })
    };
    let figure = |file: &str, media: &str, float: &str| {
        json!({ "type": "figure", "attrs": {
        "file": file, "media": media, "size": "column", "float": float, "width": 300, "height": 300 } })
    };
    let long = "Mai looked at the river, and the river looked back. ".repeat(6);
    desk.core.save(&one, json!({ "type": "doc", "content": [figure(&picture, "image", "left"), words(&long)] }));
    desk.core.save(&two, json!({ "type": "doc", "content": [words("Salt."), figure(&sound, "audio", "none")] }));
    desk.settle();
    desk.click("read-book");
    desk.wait(0.5);
    // The text stands beside the picture.
    let beside =
        desk.rt.elements().into_iter().find(|one| one.text.as_deref().is_some_and(|text| text.contains("Mai looked")));
    let ([x, y, ..], [px, py, pw, ph]) = (beside.unwrap().rect, places(&desk, "media-1")[0]);
    assert!(x > px + pw && y < py + ph, "the text is at {x}, {y}, the picture at {px}, {py}, {pw} wide");
    // The sound has its controls, and footnotes are counted through.
    assert_eq!(places(&desk, "controls").len(), 1);
    assert!(desk.shows("Salt.2") && desk.shows("river looked back. 1"), "{}", desk.words());
}

#[test]
fn a_long_book_is_set_little_by_little() {
    let mut book = String::new();
    let mut desk = Desk::sized((1100.0, 700.0), |core| {
        book = core.note("root", "book", "Long", json!({}));
        for chapter in 0..40 {
            let lines: Vec<String> = (0..30).map(|line| format!("Line {line} of chapter {chapter}.")).collect();
            core.text(&book, &format!("Chapter {chapter}"), &lines.iter().map(String::as_str).collect::<Vec<_>>());
        }
    });
    desk.open(&book);
    desk.click("read-book");
    assert!(desk.shows("Line 2 of chapter 0.") && !desk.shows("chapter 9."));
    let open = |desk: &Desk| places(desk, "").len();
    let first = open(&desk);
    for chapter in [39, 20, 0] {
        let id = desk.core.run("tree.children", json!({ "parent": book })).unwrap()[chapter]["id"].clone();
        desk.click(&format!("chapter-{}", id.as_str().unwrap()));
        desk.settle();
        assert!(desk.shows(&format!("Line 1 of chapter {chapter}.")), "{}", desk.words());
    }
    // Everything can also be reached with the wheel, and nothing is missing on the way.
    let mut last = 0;
    for _ in 0..200 {
        if desk.shows("Line 29 of chapter 39.") {
            break;
        }
        desk.rt.wheel(500.0, 400.0, -600.0);
        desk.settle();
        let words = desk.words();
        let seen: Vec<usize> = (0..40).filter(|n| words.contains(&format!("of chapter {n}."))).collect();
        assert!(!seen.is_empty() && seen[0] <= last + 1, "after {last} comes {seen:?}");
        last = seen[0];
    }
    assert!(desk.shows("Line 29 of chapter 39."), "it ends with {last}");
    assert!(open(&desk) < first * 2, "what is far away isn't drawn");
}

fn button(desk: &Desk, name: &str) -> String {
    let start = format!("{name}-");
    desk.rt.elements().into_iter().find_map(|e| e.key.filter(|key| key.starts_with(&start))).unwrap()
}

#[test]
fn the_letters_of_the_reading_view_get_larger() {
    let (mut desk, _) = desk();
    desk.press("Mod+Shift+E");
    let (larger, smaller) = (button(&desk, "larger"), button(&desk, "smaller"));
    desk.click(&larger);
    desk.click(&larger);
    desk.click(&smaller);
    assert_eq!(settings(desk.state()).size, 20.0);
}

#[test]
fn a_book_is_read_aloud() {
    let (mut desk, _) = desk();
    let fake = FakeSpeech::new();
    let online = SpeechVoice::new("cloud", "Online", "en-US").local_service(false);
    fake.set_voices(vec![online, SpeechVoice::new("an", "An", "vi-VN"), SpeechVoice::new("hazel", "Hazel", "en-GB")]);
    desk.rt.state.set(Reader::new(Some(Speech::fake(&fake))));
    desk.click("read-book");
    let aloud = button(&desk, "aloud");
    desk.click(&aloud);
    for _ in 0..4 {
        fake.emit_started();
        desk.settle();
        fake.finish_active();
        desk.settle();
    }
    let spoken: Vec<String> = fake.spoken().iter().map(|one| one.text.clone()).collect();
    assert_eq!(
        spoken,
        ["Chapter 1", "The river was low.", "Mai looked at the river.", "Chapter 2", "Salt on the river."]
    );
    // Only a voice of this computer: others send the text to a company's server.
    assert!(fake.spoken().iter().all(|one| one.options.voice_id() == Some("hazel")));
    desk.click(&aloud);
    let stopped = fake.spoken().len();
    fake.finish_active();
    desk.settle();
    assert_eq!(fake.spoken().len(), stopped);
}

#[test]
fn a_computer_without_a_voice_says_so() {
    let (mut desk, _) = desk();
    let fake = FakeSpeech::new();
    fake.set_voices(Vec::new());
    desk.rt.state.set(Reader::new(Some(Speech::fake(&fake))));
    desk.click("read-book");
    let aloud = button(&desk, "aloud");
    desk.click(&aloud);
    assert!(desk.shows("There is no voice on this computer that could read aloud."));
}

#[test]
fn a_book_is_printed_as_one_page() {
    let (mut desk, _) = desk();
    // The system has shown it.
    desk.core.answer("print.page", |_| Ok(Value::Null));
    desk.click("read-book");
    let print = button(&desk, "print");
    desk.click(&print);
    let asked = desk.core.calls("print.page").remove(0);
    assert_eq!(asked["title"], "The Salt Road");
    let page = asked["html"].as_str().unwrap().to_owned();
    for part in [
        "<h1>The Salt Road</h1>",
        "<h2 class=\"heading\">Chapter 1</h2>",
        "The river was low.",
        "class=\"scene\">* * *</p>",
        "font-family: 'Literata'",
        "print()",
    ] {
        assert!(page.contains(part), "{part} is missing");
    }
    assert!(!page.contains("media:") && !page.contains("http"));
    assert!(desk.rt.take_path_requests().is_empty());
    // It can't, so a browser gets a file.
    let path = desk.dir.path().join("print.html");
    std::fs::write(&path, "").unwrap();
    let answer = json!(path);
    desk.core.answer("print.page", move |_| Ok(answer.clone()));
    desk.click(&print);
    assert_eq!(desk.rt.take_path_requests().len(), 1);
}

#[test]
fn a_book_says_which_of_its_texts_are_still_underway() {
    let (mut desk, [book, _, two, scene, ..]) = desk();
    for command in ["book.texts", "book.read"] {
        let mut answer = desk.core.run(command, json!({ "id": book })).unwrap();
        for part in answer["parts"].as_array_mut().unwrap() {
            let late = [(&two, "Chapter 2"), (&scene, "At night")].into_iter().find(|(id, _)| part["id"] == **id);
            if let Some((_, title)) = late {
                (part["underway"], part["doc"], part["html"]) = (json!(title), doc(&[""]), json!("<p><br></p>"));
            }
        }
        desk.core.answer(command, move |_| Ok(answer.clone()));
    }
    desk.core.answer("book.underway", |_| Ok(json!(["Chapter 2", "At night"])));
    desk.core.answer("print.page", |_| Ok(Value::Null));
    desk.click("read-book");
    let gap = |title: &str| format!("The text of “{title}” is still on its way from your other device.");
    assert!(desk.shows(&gap("Chapter 2")) && desk.shows(&gap("At night")) && desk.shows("Rain."), "{}", desk.words());

    // Nothing is printed before that is clear.
    let print = button(&desk, "print");
    desk.click(&print);
    assert!(desk.shows("Print without the text of 2 notes?") && desk.shows("“Chapter 2” and “At night”"));
    desk.click("question-no");
    assert!(desk.core.calls("print.page").is_empty());
    desk.click(&print);
    desk.click("question-yes");
    let page = desk.core.calls("print.page").remove(0)["html"].as_str().unwrap().to_owned();
    assert!(page.contains(&format!("<p class=\"underway\">{}</p>", gap("At night"))) && page.contains("Rain."));

    // What comes shows by itself, but not while the lines of the book are read aloud.
    let fake = FakeSpeech::new();
    fake.set_voices(vec![SpeechVoice::new("hazel", "Hazel", "en-GB")]);
    desk.rt.state.set(Reader::new(Some(Speech::fake(&fake))));
    let aloud = button(&desk, "aloud");
    desk.click(&aloud);
    ["book.texts", "book.read", "book.underway"].iter().for_each(|command| desk.core.heal(command));
    let content = [(two, "new".to_owned())].into();
    desk.core.tell(Event::Changes(Changes { content, synced: true, ..Changes::default() }));
    desk.settle();
    assert!(desk.shows(&gap("Chapter 2")));
    desk.click(&aloud);
    assert!(desk.shows("Salt on the river.") && !desk.shows("on its way"), "{}", desk.words());
}

#[test]
fn a_locked_chapter_has_to_be_unlocked_before_reading() {
    let mut book = String::new();
    let mut desk = Desk::new(|core| {
        book = core.note("root", "book", "Secret", json!({}));
        let one = core.text(&book, "Chapter 1", &["Hidden words."]);
        core.run("protect.set", json!({ "password": "eight letters" })).unwrap();
        core.run("protect.note", json!({ "id": one, "on": true })).unwrap();
        core.run("protect.lock", json!({})).unwrap();
    });
    desk.open(&book);
    desk.press("Mod+Shift+E");
    assert!(!desk.shows("Hidden words."));
    desk.click("read-again");
    desk.write("eight letters");
    desk.press("Enter");
    assert!(desk.shows("Hidden words."), "{}", desk.words());
}

#[test]
fn a_name_is_replaced_in_the_whole_book() {
    let (mut desk, [_, one, two, scene, ..]) = desk();
    desk.click("find-in-book");
    assert!(desk.shows("Find and replace in The Salt Road"));
    desk.write("river");
    desk.wait(0.3);
    assert!(desk.shows("4 matches in 3 notes"), "{}", desk.words());
    desk.click("find-with");
    desk.write("sea");
    // One is left alone, and one chapter as a whole.
    desk.click(&format!("hit-{one}-1"));
    desk.click(&format!("all-in-{scene}"));
    assert!(desk.shows("Replace 2"), "{}", desk.words());
    desk.click("replace");
    assert!(desk.shows("Replace 2 matches?") && desk.shows("“river” becomes “sea” in 3 notes."), "{}", desk.words());
    desk.click("question-yes");
    assert!(desk.shows("Replaced 2 matches."));
    assert_eq!(plain(&desk.core.get(&one)), "The sea was low.\nMai looked at the river.");
    assert_eq!(
        (plain(&desk.core.get(&two)), plain(&desk.core.get(&scene))),
        ("Salt on the sea.".into(), "No river here, only rain.".into())
    );
    assert!(desk.shows("2 matches in 2 notes"));
    // Its present version was kept, and one goes there from here.
    let kept = desk.core.run("history.list", json!({ "id": two })).unwrap();
    assert_eq!(kept[0]["reason"], "replace");
    desk.click(&format!("found-in-{scene}"));
    assert_eq!((note(&desk), workspace(desk.state()).tab().panes.len()), (Some(scene), 2));
}

#[test]
fn capitals_and_parts_of_words_count_only_if_wanted() {
    let (mut desk, _) = desk();
    desk.press("Mod+Shift+R");
    desk.write("RIV");
    desk.wait(0.3);
    assert!(desk.shows("No matches."));
    desk.click("match-capitals");
    desk.click("whole-words");
    desk.wait(0.3);
    assert!(desk.shows("4 matches in 3 notes"), "{}", desk.words());
}
