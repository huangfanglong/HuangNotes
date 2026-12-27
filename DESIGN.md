# Design

The values are in `crates/base/src/theme.rs` for the desktop app and in
`ui/src/styles` for the page of a server. This file says what they are for.

## Idea

Somebody looks at this for hours, often in the evening. So the text has the
strongest contrast on screen, everything around it is grey, and colour is kept
for what can be pressed or is selected.

It is an ordinary note program first. Books have their own page and their own
tools, and those stay inside the book.

## Frame

- The window has no title bar of the system on Windows and Linux. The strip at
  the top holds the search, the tabs and the window's buttons; its empty parts
  move the window. A Mac keeps its own title bar.
- Tools, tree and strip share one ground, the frame. The page lies on it with a
  rounded corner, and the tab in front is of a piece with the page.
- The bar at the left is 48 pixels wide and always there, so that nothing is out
  of reach while the tree is hidden: notes above, the program itself below.
- A page stays as it is in a tab behind: its place in the text, the caret and what
  can be undone.
- The buttons of the window are 46 pixels wide with signs of 10, as Windows draws
  them. Only the one that closes turns red.

## Colour

- **Greys** (`tokens.css`): one family with a trace of the accent's hue. The frame
  is a step darker than the page, menus and the side panel a step apart from it.
  Nothing is pure white or pure black.
- **Light and dark** have their own values, neither is computed from the other.
  The sun or moon in the bar at the left switches, the settings can also follow
  the system. `native/src/frame.rs` gives Windows the matching colours for the
  edge of the window.
- **Accent** (`accents.css`): one for the whole app, chosen in the settings. Pine
  is the default; slate, ink blue, mulberry and graphite are the others. It is for
  the main button, focus, links, the caret and selections. No area larger than a
  button is filled with it.
- **Covers** (`cloth.css`): nine dulled cloth colours for books without a picture.
  A book's colour shows on its cover and as a ring in the maps, never in the
  interface around it.
- **Markers**: four, as pale as paper. `ui/src/lib/marks.ts` names them, and
  `crates/doc` has the fixed colours that exports use.
- **Status** is told by a circle that fills up, so it needs no colour.

`contrast.test.ts` holds every pair of text and ground to 4.5:1, in all accents
and both themes. The web clipper copies the same values, and its test compares
them.

Tried and rejected: a saturated yellow around a white page, an interface that
takes on the colour of the open book, and a first page that is a shelf of books.

## Type

- Interface: Archivo, 12 to 32 pixels in steps of about 1.14. Weight 400 for
  text, 560 for controls, 640 for headings.
- Texts: Literata at 19 pixels, 1.7 lines, 66 characters. Six other faces and
  every font of the computer, the size, the spacing and the page width can be
  chosen, for all notes or for one. Paragraphs have space between them; in a book
  their first line is indented instead.
- A page can be as wide as the window. Then 28 to 64 pixels stay free at both
  sides, which is room for the icon beside the title.
- What can be dragged to make something wider shows only when the pointer is
  there: a line of 2 pixels, in the accent where it can be pressed. That of a text
  shows in grey as soon as the pointer comes near, with a grip at its height,
  because nothing else tells where the text ends. It hides from whoever writes.
- Fonts look about equally large at the same size: half of the difference between
  their x-height and Literata's is evened out. Letters that a font lacks come from
  Literata, or from Archivo where the font has no serifs.
- A list of fonts shows each name in its own font and tries the one under the
  pointer out in the text.
- Chinese and Japanese fall back to the serif faces of the system in texts and to
  its sans faces in the interface.

## Shape

Corners of 4 pixels on small things, 6 on buttons, fields and rows, 10 on what
floats and on the page. Rows and hairlines instead of boxes and cards. Only what
floats has a shadow: menus, dialogs, the bar above a selection. Rows in the tree
are 30 pixels high, buttons 34. The tools of a row appear with the pointer. Every
line of a list has the icon of its note.

## Motion

140 ms for a change of colour, 220 ms for a change of place, nothing with reduced
motion. Nothing moves by itself.

## The manuscript strip

The manuscript is drawn as a strip, one piece for each chapter, as long as the
chapter and darker the more finished it is. Above the page it is three pixels
high and grey, with the open chapter in the accent; it grows when the pointer
comes near. On the page of the book it is tall enough to show a line for each
printed page, and it ends in the outline of what is still to be written.

## Words

Sentences in plain words and sentence case. No taglines, no exclamation marks. A
button says what it does. An error says what happened and what to do next.
