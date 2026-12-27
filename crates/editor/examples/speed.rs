//! How long the page of a text takes for what is done most:
//! `cargo run --release -p huangnotes-editor --example speed`
use std::time::Instant;

use huangnotes_base::look::Paragraphs;
use huangnotes_base::testing::press;
use rune::{Key, KeyEvent, Mods};
use serde_json::{Value, json};

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;

const LONG: &str = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out one by one, and only then did she notice that her hands had stopped shaking.";

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    for words in [3_000, 10_000, 30_000, 100_000] {
        let one = LONG.split(' ').count();
        let blocks: Vec<Value> = (0..words / one / 3).map(|i| p(&format!("{i} {LONG} {LONG} {LONG}"))).collect();
        let content = json!({ "type": "doc", "content": blocks });
        let mut own = setting();
        own.look.paragraphs = Paragraphs::Indent;
        let start = Instant::now();
        let mut rt = start_with(content, own);
        let opened = ms(start);
        let _ = part(&rt).counted();
        tap(&mut rt, 300.0, 300.0);
        for place in ["Mod+Home", "Mod+End"] {
            let start = Instant::now();
            press(&mut rt, place);
            let went = ms(start);
            let mut all: Vec<f64> = Vec::new();
            for letter in "And so it went on for a while, without a word. ".repeat(3).chars() {
                let start = Instant::now();
                rt.key(KeyEvent { key: Key::Text(letter.into()), mods: Mods::default() });
                rt.frame(1.0 / 60.0);
                all.push(ms(start));
            }
            all.sort_by(f64::total_cmp);
            let middle = all[all.len() / 2];
            println!(
                "{words} words: opened {opened:.1} ms, {place} {went:.1} ms, a letter {middle:.2} ms, at most {:.2} ms",
                all[all.len() - 1]
            );
        }
        let start = Instant::now();
        for _ in 0..60 {
            rt.wheel(400.0, 300.0, -120.0);
            rt.frame(1.0 / 60.0);
        }
        println!("  scrolling: {:.2} ms a frame", ms(start) / 60.0);
        let start = Instant::now();
        let _ = part(&rt).read();
        println!("  reading what is stored: {:.1} ms", ms(start));
    }
}
