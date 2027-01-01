<p align="center">
  <img src="native/icon.svg" width="128" alt="The character 黃 in seal script, and a pencil">
</p>

<h1 align="center">HuangNotes</h1>

<p align="center">An app for novel-writing, research-making, note-taking.</p>

HuangNotes keeps your notes in a tree. Any note can hold other notes, and the same
note can appear in several places. Besides text there are spreadsheets, mind maps,
sketches and maps of how notes relate, and a note can be a whole book with its
chapters. It is made for big collections, 100,000 notes and more.

It runs on your own computer. If you use more than one, they stay in sync through
OneDrive, Telegram, Proton Mail, a shared folder or a server of your own. Your notes
are encrypted before they leave your computer.

## Getting started

Download `HuangNotes.exe` from the
[latest release](https://github.com/huangfanglong/HuangNotes/releases/latest) and open it.
It is a single file without an installer, which you can copy to other Windows PCs. The
app hasn't been tried on macOS or Linux.

To build it yourself, install [Rust](https://rustup.rs) and the Visual Studio Build Tools,
then run this in the project's folder:

```
cargo build --release -p huangnotes-native
```

That makes `target/release/HuangNotes.exe`.

If the app ever closes by itself, `crashes.txt` next to `HuangNotes.exe` says what
happened. Nobody gets it unless you send it. In a folder that only administrators can
change, such as Program Files, the app can't write it, so it is next to your library then.

It opens the notes of the older version, made with Tauri, and syncs with computers
that still have it. Just don't run both at once on the same computer.

## Notes

- The + above the tree makes a new note, spreadsheet, map or sketch. The + on a line
  of the tree puts it inside that note.
- "Also show it in", in a note's menu, puts the note in a second place. "Show only
  this branch" hides the rest of the tree.
- Notes open in tabs, as in a browser, and two can sit side by side.
- Type `/` for pictures, videos, tables, footnotes and more, and `@` to link another
  note. Markdown works too.
- Aa above a note changes its font, size, spacing and page width, or those of a whole
  book. You can also drag the edge of the text to make the page wider.
- You can use any font on your computer. It syncs along with your notes, unless its
  maker doesn't allow copies.
- Spelling is checked in the languages Windows has a dictionary for. You can switch it
  off for a note, a book or everything.
- Frames in sketches fit themselves to the picture or text inside.
- Older versions are kept while you write. History, at the side, compares them and
  brings them back. Ctrl+S keeps one right away.
- A note protected with a password is encrypted on your computer too.
- You can import and export Word, EPUB, Markdown, HTML and plain text. For a PDF,
  print from the reading view.

## Books

A book is a note, and the notes inside it are its chapters, in the order of the tree.
Chapters can hold scenes, and parts can hold chapters.

Mark notes on people, places and research with "Keep out of the manuscript". They stay
with the book, but aren't counted or exported.

The strip above a chapter shows the whole book, one piece for each chapter. The longer
the chapter, the longer its piece, and the more finished it is, the darker.

For agents and publishers there is an export to Word in the format they ask for.

## Sync

Choose where to sync in Settings, Sync. On the first computer you make up a passphrase,
on the others you enter it once. If one of those asks whether it is your first, answer
"No, another one already does". Keep the passphrase safe, because nobody can recover it.

- **OneDrive** is the easiest, because Windows already has it. Use the same Microsoft
  account on all computers. 5 GB are free, shared with your other files there.
- **Telegram** keeps your notes in a private channel of your own account and has no size
  limit. You first need an `api_id` and an `api_hash` from
  [my.telegram.org](https://my.telegram.org), under API development tools. Telegram
  [watches accounts](https://core.telegram.org/api/obtaining_api_id) that sign in
  through other apps and may close one, so don't make it your only backup.
- **Proton Mail** needs [Proton Mail Bridge](https://proton.me/mail/bridge) on each
  computer, which is part of the paid plans. Other mailboxes with IMAP work too.
- **A folder** that reaches your other computers: through Proton Drive or Syncthing, on
  a network drive or on a USB stick.
- **Your own server**, see below.

Once the cloud at the lower left has a check mark, everything is uploaded and you can
switch the computer off.

If you change different paragraphs of a note on two computers, both changes stay. If you
change the same words, the later change stays in the text and the other one goes to the
note's history.

Deleted notes stay in the trash for 15 days. After that they are gone everywhere, with
their history and pictures, so you never have to tidy up by hand.

If you set up two computers as if each were the first, they have separate notes.
HuangNotes tells you, and Settings, Sync joins them without losing any.

## Your own server

With a server you can write in a browser, and your computers can sync through it.

```
npm install
npm run build
cargo build --release -p huangnotes-server
target/release/huangnotes-server password --data /srv/huangnotes
target/release/huangnotes-server --data /srv/huangnotes --listen 127.0.0.1:8470
```

The fourth line sets your password, the last one starts the server. To connect a
computer, make a token in the browser under Settings, Devices, and enter it in the app
with the server's address. If the server can be reached from the internet, it needs
HTTPS in front of it.

What your computers sync is encrypted, and the server can't read it unless you also open
your notes there in the browser.

## Web clipper

This browser extension saves pages, pictures and quotes to your notes.

```
npm install
npm run clipper
```

- **Chrome, Edge, Brave:** open `chrome://extensions`, turn on developer mode and load
  `clipper/dist/chrome`.
- **Firefox:** open `about:debugging` and load `clipper/dist/firefox/manifest.json`.
  Firefox forgets it when you close it.

Then turn the clipper on in the app, in Settings, Web clipper, and copy its code into
the extension. [clipper/README.md](clipper/README.md) has more.

## Where your notes are

They are in `%LOCALAPPDATA%\com.huangfanglong.huangnotes\library`: the notes in
`library.db`, pictures, videos and fonts in `files`, and daily copies of the notes in
`backups`. To keep them somewhere else, set `HUANGNOTES_DATA` to another folder.

Everything you sync is encrypted. On your own computer only protected notes are, so
anyone who can open that folder can read the others.

## Working on the code

```
cargo run -p huangnotes-native    # start the app
cargo test                        # test everything in Rust
npm run dev                       # the server's page, needs a server on port 8470
npm run check                     # check the types of the page and the clipper
npm test                          # test both
npm run notices                   # renew the list of parts by others
```

[docs/architecture.md](docs/architecture.md) explains how the parts fit together,
[docs/rune.md](docs/rune.md) how the app's interface is made, and
[DESIGN.md](DESIGN.md) how it looks and why.

## License

HuangNotes is free software under the [GNU Affero General Public License, version 3](LICENSE).
You may use it for anything, change it and pass it on, also for money. If you give others a
changed version, or let them use one over a network, they must be able to get its code under
the same license. There is no warranty.

This is about the app only. What you write with it is yours.

Copyright © 2026 Huang Fang Long. The app contains fonts, icons and libraries by others,
which keep [their own licenses](THIRD_PARTY_NOTICES.md). It shows all of this itself, in
Settings, License.
