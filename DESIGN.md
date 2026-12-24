# Design

The values are in `ui/src/styles`. This file says what they are for.

## Idea

A novelist looks at this for hours, often in the evening. So the text has the
strongest contrast on screen, everything around it is grey, and colour is kept
for what can be pressed or is selected.

## Colour

- **Greys** (`tokens.css`): one family with a trace of the accent's hue. The tree
  is a step darker than the page, menus and the side panel a step apart from it.
  Nothing is pure white or pure black.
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

Tried and rejected: a saturated yellow around a white page, and an interface that
takes on the colour of the open book.

## Type

- Interface: Archivo, 12 to 32 pixels in steps of about 1.14. Weight 400 for
  text, 560 for controls, 640 for headings.
- Manuscript: Literata at 19 pixels, 1.7 lines, 66 characters. The writer can
  choose six other faces, the size, the spacing and the width.
- Chinese and Japanese fall back to the serif faces of the system in the
  manuscript and to its sans faces in the interface.

## Shape

Corners of 2 to 6 pixels. Rows and hairlines instead of boxes and cards. Only
what floats has a shadow: menus, dialogs, the bar above a selection. Rows in the
tree are 30 pixels high, buttons 34.

## Motion

140 ms for a change of colour, 220 ms for a change of place, nothing with reduced
motion. Nothing moves by itself.

## The strip

The manuscript is drawn as a strip, one piece for each chapter, as long as the
chapter and darker the more finished it is. Above the page it is three pixels
high and grey, with the open chapter in the accent; it grows when the pointer
comes near. On the page of the book it is tall enough to show a line for each
printed page, and it ends in the outline of what is still to be written.

## Words

Sentences in plain words and sentence case. No taglines, no exclamation marks. A
button says what it does. An error says what happened and what to do next.
