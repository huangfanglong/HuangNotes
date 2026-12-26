# Architecture

HuangNotes is a Rust core with a Svelte interface. The desktop app (Tauri 2) and
the self-hosted server run the same core and show the same interface.

| Path | What it holds |
|---|---|
| `crates/doc` | Document format: text, Markdown, HTML, DOCX, EPUB, diff, three-way merge, find and replace. No I/O. |
| `crates/remote` | The `Remote` trait: a dumb store of immutable, already encrypted objects. Memory and folder implementations. |
| `crates/bridges` | `Remote` over Telegram, IMAP (Proton Mail Bridge) and a HuangNotes server. |
| `crates/core` | The library: SQLite, tree, content, history, search, files, encryption, sync engine. |
| `crates/app` | Commands the interface calls, and the background sync manager. |
| `crates/server` | HTTP: interface, commands, media, sync hub, web clipper endpoint. |
| `desktop` | Tauri shell. |
| `ui` | Interface. |
| `clipper` | Browser extension. |

## The desktop window

The interface draws the strip at the top, so the window has no title bar on
Windows and Linux (`tauri.conf.json`; `tauri.macos.conf.json` leaves a Mac its
own). Empty parts of the strip carry `data-tauri-drag-region`. On Windows
WebView2 makes a native caption of them, with everything that belongs to one:
moving, a double click for the full size, the window's menu, snapping to an edge.

Windows 11 offers its layouts only over a button that it knows. So
`desktop/src/frame.rs` lays an empty window over the one on the page, which
answers for it and tells the page what the pointer does there.

## Document format

Text notes store ProseMirror JSON. The core keeps nodes it doesn't know and
skips them on export. The editor refuses to open a text with one, because saving
would drop it.

Blocks: `doc`, `paragraph {textAlign}`, `heading {level 1-4, textAlign}`,
`blockquote`, `bulletList`, `orderedList {start}`, `listItem`, `taskList`,
`taskItem {checked}`, `codeBlock {language}`, `horizontalRule` (a scene break),
`table`, `tableRow`, `tableHeader`, `tableCell {colspan, rowspan, colwidth}`,
`figure`, `noteEmbed {note}`.

Inline: `text`, `hardBreak`, `footnote {text}`.

Marks: `bold`, `italic`, `underline`, `strike`, `code`, `subscript`,
`superscript`, `highlight {color: 1-4}`, `link {href}`, `comment {id, text, at}`,
`ruby {rt}`.

`link.href` is `http:`, `https:`, `mailto:` or `note:<note id>`.
`highlight.color` is the number of a marker: green, blue, rose, sand. Imports take
the nearest one; exports write a fixed colour.
`comment` is a private margin note. Exports leave it out and keep the text.
`ruby` puts a reading (furigana, pinyin) above the text it covers.

`figure` holds one media file. Its inline content is the caption.

| Attribute | Values |
|---|---|
| `file` | BLAKE3 hash of the file, 64 hex digits |
| `media` | `image`, `video`, `audio` |
| `alt` | text |
| `size` | `small`, `column`, `wide`, `full` |
| `float` | `none`, `left`, `right` |
| `width`, `height` | intrinsic pixels, or null |
| `loop`, `autoplay`, `muted` | booleans, video only |

### Counting words

A Han, Hiragana or Katakana character counts as one word. Otherwise a word is a
run of letters and digits; an apostrophe, a right single quote or a hyphen
between two of them does not split it. Rust (`doc::text`) and the interface
(`ui/src/lib/words.ts`) follow the same rule and share test cases.

Other kinds of notes store one JSON object each. Two lists at its top tell the
core what it refers to: `files` (hashes) and `notes` (ids).

| Kind | Content |
|---|---|
| `sheet` | `cells` by name, with what was typed in `v`; computed values are never stored |
| `mindmap` | `root`, a tree of topics with `text` |
| `sketch` | Excalidraw `elements`, `images` by file id, `preview` as SVG |
| `map` | `places` of notes on a canvas; the relations belong to the notes |

## Library

One SQLite file and a folder of files named by their hash. `crates/core/src/db.rs`
describes every table.

- **Tree.** A note has a row; each of its places in the tree is a branch with a
  position key. Moving a note changes one row.
- **Search.** An FTS5 index without a copy of the text. Han and Kana characters
  are indexed one by one, `đ` as `d`.
- **Protected notes** are encrypted with a random key, which is locked with the
  password (Argon2id, XChaCha20-Poly1305). They stay out of the index.
- **Text settings.** The settings hold the defaults. A note's own are its property
  `look`, any of `face`, `size`, `leading`, `measure` (characters in a line, or
  `full`), `paragraphs` and `justify`.
  What a note leaves open comes from the nearest note above it whose `look` goes
  for the notes inside: a book's always does, any other's with `inside`. The core
  hands these down with the path to a note (`Crumb.look`), the interface puts them
  together (`ui/src/lib/look.ts`).
- **Fonts.** A typeface from a computer is stored as `name` and `files`, one for
  each style, by hash. The note or the setting `typeface` that names them uses
  them like pictures: stored once, sent only if something is set in them. Marks in
  the font say whether it may be embedded in a document that is edited elsewhere;
  otherwise `files` stays empty. `crates/app/src/fonts` finds the fonts of the
  computer, `crates/core/src/fonts.rs` takes one out of a collection.
- **History** thins out with age: every version for two days, one an hour for a
  month, then one a day. Named and special versions stay.

## Sync

A remote only stores, lists and deletes named objects. Nothing is changed in
place and no device has to be online for another.

1. A device collects what changed into a pack: the whole present state of each
   thing, compressed, encrypted, under a name that tells nothing.
2. Every other device reads packs it hasn't seen and merges them.
3. A device clears what is out of date (`crates/core/src/sync/clear.rs`).

A folder that OneDrive or another program carries is a remote like any other,
except that files may arrive late and in any order. What a device puts there stays
in the table `underway` until the program has uploaded it. On Windows that can be
told for every program whose files may be online only (`crates/app/src/cloud.rs`);
elsewhere nothing is said about it.

**Clearing.** For every pack a device remembers what is in it and which of that may
stand nowhere else (`pack_items.live`). It writes packs anew, with what is left of
use in them, when something in them was deleted for good, when more than half of
a large one is out of date, or when 64 small ones lie there. It deletes packs with
nothing left in them, and files that no note shows.

Two devices may do this at once, so each gives something up only after reading it
in another pack: in a newer state, or in the same state in a pack written later. All
devices agree on what is later, because a pack's time comes after that of every
pack its device had read. When changes from two devices are joined, the result
goes out as a pack of its own and takes the place of both. In a folder that is
carried, packs without use stay for another hour.

A remote is listed in full once a week, a folder every time. What is missing
although it was of use is sent again: files at once, packs after a day, in which the
pack that took their place may still arrive.

Which files a note shows decides what is deleted, so locked devices have to know
it too. Records of encrypted text name its files; if one doesn't, nothing is
deleted until the notes are unlocked. A file stays on the disk of a device for
30 days after its last use.

Deleting a note for good is final. Its row remains, with the edits that the device
knew of which deleted it. A device with others keeps its text as a new note.

Merging needs no server and gives the same result in any order:

- Titles, single properties, places in the tree and shared settings carry a hybrid
  logical clock. The later one wins, field by field.
- Content carries a version vector. If neither version contains the other, the
  two are merged paragraph by paragraph against their common ancestor. Where both
  changed the same words, the later wins and the other becomes a version in the
  history.
- Trees are repaired afterwards: loops are cut, notes without a reachable place
  go to the top level, and writing in a note beats deleting it earlier.

`crates/core/src/sync/tests.rs` runs three devices through random edits and
checks that they agree and that no line is lost. `tests/clear.rs` lets them delete
for good and clear as well, over a folder whose files arrive in any order, and
checks that a new device finds everything there and that nothing else is left.
`SEEDS=1-50` runs more of these histories.

The library key is random. A header on the remote holds it, locked with the sync
passphrase. Object names and file hashes are keyed, so a remote sees sizes and
times only.
