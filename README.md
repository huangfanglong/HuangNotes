# HuangNotes

Notes in a tree, for collections of any size. Any note can hold other notes and
be in several places at once. Besides texts there are spreadsheets, mind maps,
sketches and relation maps, and books for writing novels. It runs as a desktop
app and, if you want, on your own server. Devices sync through your own Telegram
account, Proton Mail, a HuangNotes server or a shared folder. Everything is
encrypted before it leaves a device.

## Run it

The desktop app needs [Rust](https://rustup.rs), which gets the version named in
`rust-toolchain.toml` by itself, and on Windows the Visual Studio Build Tools.

```
cargo run -p huangnotes-native                # start the app from source
cargo build --release -p huangnotes-native    # target/release/HuangNotes.exe
```

It is one file that needs nothing else but Windows and can be copied to another PC.
WebView2, which Windows 11 has, is used for printing only. The interface is written in
Rust with [Rune](docs/rune.md). It has only been tried on Windows so far.

The version before was made with Tauri. This one opens the library that it left, and
computers that still have it go on syncing. The two don't notice each other, so close the
old one before you start this one on the same computer.

## Notes

- The bar at the left makes a new note, searches, goes to a note by its title and
  lists the recent ones. Below are sync, dark or light, trash and settings.
- A note that holds others lists them below its text. "Also show it in" in its
  menu puts it in a second place, "Show only this branch" narrows the tree to it.
- A new note, spreadsheet, map or sketch starts from the + above the tree, from
  the + that appears on a line of it (inside that note), or from a right click
  anywhere in the tree.
- Notes open in tabs, which come back at the next start. Ctrl+click or the middle
  button opens one behind, Ctrl+T, Ctrl+W and Ctrl+Tab work as in a browser. The
  menu of a note also opens it beside the one that is there.
- Settings, Text says how texts look: typeface, size, spacing and the page width,
  up to the whole window. The button Aa above a note sets that note alone, or a
  whole book. The page width can also be dragged: a line with a grip shows when
  the pointer comes near the left or right edge of the text. A double click on it
  goes back to the default.
- Misspelled words are marked where Windows has a dictionary for the language of a
  text, paragraph by paragraph. All others stay unmarked, and so do names such as
  Nguyễn in the middle of an English text. "Check spelling" in
  Settings, Text switches the marks off everywhere, the one behind Aa for a note or
  a whole book. The page in a browser goes by the browser's own languages.
- The list of typefaces has seven that come with the app and all fonts of the
  computer. A font you choose is stored with your notes and syncs with them, so
  devices without it show it as well. Fonts whose maker forbids copies stay where
  they are; elsewhere one of the seven stands in for them. A page in a browser
  isn't told which fonts a computer has and offers the seven and yours.
- The texts of a sketch have the same list, with four more that were made for
  drawings. Choose one in the panel that shows when a text is selected or the text
  tool is active. Other notes show the sketch in its fonts, and pictures exported
  from its menu contain them.
- A frame in a sketch (key F) fits itself around what you draw it around: exactly
  around pictures, with a margin around everything else. A click on a picture or a
  text is enough. It stays that way when they change, and moves with a picture that
  fills it. Give it another size by hand, or switch off "Fit to contents" in the
  panel, and it keeps that. Its colour and thickness are there as well.
- In a text, `/` inserts a picture, video, list, table, footnote, sheet, mind map
  or sketch. `@` links another note. Markdown works while typing and pasting.
  Settings, Shortcuts lists the rest.
- A version is kept every ten minutes of writing, before every large cut and
  whenever you press Ctrl+S. The side panel's History compares and restores.
- Import reads Word, EPUB, Markdown, HTML and plain text, and folders of them.
  Export writes the same and, for a spreadsheet, CSV, for a mind map, SVG. For
  PDF, print from the reading view.

## Books

- A book is a note whose children, in the order of the tree, are its chapters.
  Chapters can hold scenes, and parts can hold chapters.
- Notes marked "Keep out of the manuscript" (people, places, research) stay in
  the book's tree but out of its word count and its exports.
- The strip above a chapter is the whole manuscript: a piece for each chapter, as
  long as the chapter, darker the more finished it is.
- A book can also be exported as Word in the format that agents and publishers
  ask for.

## Sync

The first device chooses a passphrase. Every other device signs in to the same
place and enters it once. Nobody can recover the passphrase.

**OneDrive.** The simplest way on Windows, where OneDrive is already there.
Choose it in Settings, Sync: HuangNotes finds the folder that OneDrive keeps on
the computer and puts its encrypted files into `HuangNotes` in it. OneDrive
carries them to your other computers, which have to be signed in to the same
Microsoft account. On the second one say that another computer already syncs
there: HuangNotes then waits until the files have arrived and asks for the
passphrase. A free account has 5 GB, shared with everything else in OneDrive and
with attachments in Outlook. OneDrive has to be running on each computer, which
it does from the start unless you switched that off; HuangNotes says so if it
isn't. The cloud at the lower left gets its check mark when OneDrive has
uploaded everything, so that you know when the computer can be switched off.
Resting the pointer on it, or Settings, Sync, tells how much is left.

**Telegram.** Telegram wants every program to identify itself, so create an app
at [my.telegram.org](https://my.telegram.org) under API development tools and
enter its `api_id` and `api_hash` in Settings, Sync. HuangNotes then makes a
private channel in your account and stores the library there. Files of any size
work; they travel in parts. Telegram says that it
[observes all accounts](https://core.telegram.org/api/obtaining_api_id) that
sign in through unofficial programs. If it closed yours, your notes would still
be on your devices, but don't make Telegram your only backup.

**Proton Mail.** Other programs reach Proton Mail only through
[Proton Mail Bridge](https://proton.me/mail/bridge), which needs a paid plan and
has to run on each computer that syncs. Enter the IMAP user name and password
that Bridge shows. The library is stored as messages in a folder called
HuangNotes and counts towards your Proton storage. Any other IMAP mailbox works
too.

**Without a paid Proton plan**, choose OneDrive, or Folder and point it at a folder
that Proton Drive's own app keeps in sync. Syncthing, a network share or a USB stick
work the same way.

**Your own server.** See below. It stores encrypted objects and can't read them
unless you also open the library on the server itself.

**Two libraries in one place.** If a computer is connected as the first one
although another already syncs there, each has a library of its own, and neither
shows the notes of the other. HuangNotes notices that. The computer that came
later says that notes of another one are waiting; Settings, Sync brings the two
together there, with the passphrase of the other computer. The notes of both are
kept.

If two devices change different paragraphs of a note while apart, both changes
stay. If they change the same words, the later version stays in the text and the
other one goes to the note's history.

**Deleted notes.** What you delete stays in the trash for 15 days, and every
device can take it out again. After that, or when you empty the trash yourself,
it is deleted for good in all sync places, with its history, pictures and
videos, and you never have to tidy up there. The trash empties itself only while
all your sync places can be reached, because another device may have taken
something out. In OneDrive and other folders the text follows an hour after the
pictures, because the files that take its place get a head start. OneDrive keeps
deleted files in its recycle bin for up to 30 days and counts them until then;
when many go at once, it may ask whether you meant it. A note that you moved out
of a folder stays where it is, even if another device deletes that folder before
it has heard. If you had written in a note, moved it or taken it out of the
trash, and another device deletes it for good without knowing, it is kept as a
new note.

If files are deleted there by hand, HuangNotes stores them again.

## Server

```
npm install
npm run build
cargo build --release -p huangnotes-server
target/release/huangnotes-server password --data /srv/huangnotes
target/release/huangnotes-server --data /srv/huangnotes --listen 127.0.0.1:8470
```

Open it in a browser to write there. For each desktop app that should sync
through it, make a token under Settings, Devices, and enter the server's address
and the token in the app. Put a reverse proxy with HTTPS in front before opening
it to a network; the desktop app refuses plain HTTP to public addresses.

## Web clipper

```
npm run clipper
```

Then add the extension from `clipper/dist`: in Chrome, Edge or Brave open
`chrome://extensions`, turn on developer mode and load `clipper/dist/chrome`; in
Firefox open `about:debugging` and load `clipper/dist/firefox/manifest.json`,
which Firefox forgets when it closes. Turn the clipper on in the app under
Settings, Web clipper, and copy its code into the extension.
[clipper/README.md](clipper/README.md) has the details.

## Where things are

| | Windows | macOS | Linux |
|---|---|---|---|
| Library | `%LOCALAPPDATA%\com.huangfanglong.huangnotes` | `~/Library/Application Support/com.huangfanglong.huangnotes` | `~/.local/share/com.huangfanglong.huangnotes` |

`library/library.db` holds all notes, `library/files` pictures, videos and fonts,
`library/backups` a daily copy of the notes. Set `HUANGNOTES_DATA` to keep all of
it somewhere else.

What is encrypted: everything sent to a sync place, always; and on this device
the notes you protect, with their titles, history and pictures. Other notes are
readable to anyone who can read the library folder.

## Develop

```
cargo test               # everything in Rust
npm run dev              # the page of the server, needs one on port 8470
npm run check            # types of the page and the clipper
npm test                 # their tests
```

[docs/architecture.md](docs/architecture.md) explains how the parts fit together,
[DESIGN.md](DESIGN.md) how it looks and why.
