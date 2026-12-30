# Architecture

HuangNotes is a Rust core with two interfaces: the desktop app has one in Rust,
the self-hosted server shows a page in Svelte.

| Path | What it holds |
|---|---|
| `crates/doc` | Document format: text, Markdown, HTML, DOCX, EPUB, diff, three-way merge, find and replace. No I/O. |
| `crates/remote` | The `Remote` trait: a dumb store of immutable, already encrypted objects. Memory and folder implementations. |
| `crates/bridges` | `Remote` over Telegram, IMAP (Proton Mail Bridge) and a HuangNotes server. |
| `crates/core` | The library: SQLite, tree, content, history, search, files, encryption, sync engine. |
| `crates/app` | Commands the interface calls, and the background sync manager. |
| `crates/server` | HTTP: interface, commands, media, sync hub, web clipper endpoint. |
| `native`, with `crates/base`, `editor`, `sheet`, `boards`, `sketch`, `ui` | The desktop app, with its interface in Rust. See [rune.md](rune.md). |
| `ui` | The page that a server shows, in Svelte. |
| `clipper` | Browser extension. |
| `scripts` | Writes the libraries and their licenses into `THIRD_PARTY_NOTICES.md`, which the settings show (`crates/app/src/license.rs`). |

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
| `sketch` | Excalidraw `elements`, `images` by file id, `fonts` of its texts, `preview` as SVG |
| `map` | `places` of notes on a canvas; the relations belong to the notes |

## Library

One SQLite file and a folder of files named by their hash. `crates/core/src/db.rs`
describes every table.

- **Tree.** A note has a row; each of its places in the tree is a branch with a
  position key. Moving a note changes one row.
- **Search.** An FTS5 index without a copy of the text. Han and Kana characters
  are indexed one by one, `đ` as `d`.
- **Protected notes** are encrypted with a random key, which is locked with the
  password (Argon2id, XChaCha20-Poly1305). They stay out of the index. So are files
  that only they show, in their text, cover or history. Triggers of the writing
  connection remember every change of that (`TOUCHED` in `db.rs`), and after the
  transaction each file gets the form that its notes ask for (`settle_file` in
  `files.rs`). What needs the password waits until it is there.
- **Saving.** An editor names the version it started from. If the note has changed
  since, the core merges both. It also remembers what the editor sent (`Saved.sent`),
  because somebody who has gone on writing meanwhile has not seen the other changes:
  the next save names that. What can't be saved is put aside as a draft, encrypted
  for a protected note, and the window asks before anything goes that is nowhere else.
  A note stays in memory until everything written in it is stored, also when no page
  shows it any more. Drafts are looked for before a page shows its text.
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
- **Shapes for sketches.** Each shape that is kept for all sketches is a shared
  setting of its own, `shape:` and a name, with `created` and its `elements`. One
  that was removed is `null`. Only the desktop app shows them.
- **Fonts in sketches.** Excalidraw numbers its own fonts and has a list of them
  inside. `ui/src/lib/sketch/fonts.ts` adds all others there by name, so a text
  says `"fontFamily": "Georgia"`, and `fonts` at the top of the sketch has the
  typeface to that name. The panel comes from Excalidraw's own action for fonts,
  with the list of the app in it. A note shows a sketch by its `preview`, put into
  the page as shapes and words (`sketch/picture.ts`), because an SVG in an image
  can't use fonts of the page. `npm run build` writes the styles for the fonts that
  Excalidraw brings along.
- **Frames in sketches.** `ui/src/lib/sketch/frames.ts` makes a frame fit when the
  pointer is let go, just before Excalidraw looks what is in it, and after every
  change of that. Whether a frame fits, and whether a line was chosen for it, is in
  its `customData`. Excalidraw draws all frames with one line, so `ui/vite.config.ts`
  changes the two places in its code that do; a build stops if an update of
  Excalidraw no longer has them. `sketch/panel.ts` puts the fields into its panel.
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

**Two libraries.** Every library has an id, which all its objects carry, and a
random key. Two devices that are set up before they see each other's files each
make one. A device looks for the key objects of others whenever a place is
listed in full (`vault.rs`). The later library joins the older one, never the
other way round, so that two devices can't swap: it takes over its key and sends
everything anew (`Library::move_to`). Of the library it left it deletes its own
packs, and the last device to leave deletes the rest.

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

**Files of protected notes** have another name than the same files as they are, `x`
instead of `b`. Everyone with the passphrase can read a `b`, only those who know the
password too an `x`. A device stores a file again when its form has changed. One that
is locked fetches no `b` of a protected note, and puts the `x` in the place of a
readable copy that it still has, however large that is. It hands on a file that nobody
else has all the same. An `x` can only come from a device that has the file and knows
the password. Until one has stored it, readable copies stay. Whoever changed the form
deletes the old one, a day later in a folder that is carried, and only once: the
version with Tauri stores its form again when it finds it gone. The nonces of an
encrypted file come from its hash, so all devices make the same of it.

Deleting a note for good is final. Its row remains, with the edits and places that
the device knew of which deleted it. A device with others keeps the note as a new
one, in the same places and with everything inside.

**The trash** empties itself after 15 days (`crates/core/src/trash.rs`), on every
device for itself. As nobody looks at that moment, a device waits until it has
known for a day that the time is nearly up, in case its date is wrong or its
library is a backup that was put back, and until all remotes have been in reach
for ten minutes. Nothing goes that still has a place in the tree. What is deleted
this way keeps the stamp of when it was thrown away, so that a device where it was
taken out of the trash later can tell and keeps it too.

**A sync that ends in the middle.** The connection can break between two packs,
somebody pauses the sync, or the app is closed. The tree is repaired only when all
packs are there, because a note whose place comes with a later one would get another
place at the top level. So the notes to look at are written down together with each
pack (`unsettled:` in `kv`, `crates/core/src/sync/tree.rs`). A pause waits for the
rest if that is less than a megabyte. With half of the packs a note may be missing
from the tree or be inside itself, and whatever walks through the tree has to expect
that. It may also be there without what it holds (`Note.content` is null). The
interface says so instead of showing an empty page, since what somebody wrote there
would take the place of the text.

Merging needs no server and gives the same result in any order:

- Titles, single properties, places in the tree and shared settings carry a hybrid
  logical clock. The later one wins, field by field.
- Content carries a version vector. If neither version contains the other, the
  two are merged paragraph by paragraph against their common ancestor. Where both
  changed the same words, the later wins and the other becomes a version in the
  history. Bringing two versions together is no edit. The result counts the edits
  of both and nothing else, so one that a new device made from old versions gives
  way to the current text. A device also reads everything first and only merges
  what is still apart then.
- Trees are repaired afterwards: loops are cut, notes without a reachable place
  go to the top level, and writing in a note beats deleting it earlier. A note in
  the trash names the places it was known to have. If it has another, someone
  moved it out of the folder that was thrown away, and it stays.

`crates/core/src/sync/tests.rs` runs two and three devices through random edits and
checks that they agree, that no line is lost and that another device which comes later
changes nothing. Many of the syncs end in the middle. `tests/clear.rs` lets them
delete for good, take notes out of the trash and clear as well, over a folder whose
files arrive in any order. It checks that what was taken out in time is still there,
that a new device finds everything, and that nothing else is left. `tests/sealed.rs`
protects and locks notes with pictures in between, and checks that each ends in one
form, the right one. `SEEDS=1-50` runs more of these histories.

The library key is random. A header on the remote holds it, locked with the sync
passphrase. Object names and file hashes are keyed, so a remote sees sizes and
times only.
