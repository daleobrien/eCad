# How eCad's panels are laid out

The Route panel (**Ro** in the activity bar) is the pattern for every panel
in the left and right columns. This says what makes it work, so other panels
can match it. Names in `code` are the pieces to build with, in
`crates/ecad-app/src/sheet_view/`.

## Cards

- Everything is in a white card (`cards::card`). Nothing sits loose on the
  panel's grey: no bold heading with rows under it.
- A card answers one question. Route has *how should it be done* (Options),
  *do it* (Actions) and *what is there* (Connections).
- Cards come in that order: choices, then actions, then lists. A list grows
  and shrinks, so what's above it stays put. Settings made once for a board
  come after the list.
- A card's heading is its name, small and bold, with a ▾ that folds it away
  (`cards::fold_heading`). A folded card says in a few quiet words what it
  holds. A card of actions doesn't fold.
- Settings for one thing in a list go in a card of their own under it, named
  for the thing picked, not in every row. Pours is laid out this way.
- No control goes in a heading. It may hold a short quiet fact at the right.

## Rows of choices

- One row a choice: its name, then its control (`cards::option_row`). The name
  is small, quiet and at most two or three words, in a column `NAME_W` wide,
  so every control starts on the same line.
- Rows are 6 px apart and controls 28 px high.
- Pick one of a few: a strip with the one chosen raised
  (`segmented::chooser`). Turn several on and off: the same strip, each one
  raised by itself (`segmented::toggles`). Not check boxes: a sentence beside
  a box starts on no line and takes a row of its own.
- A yes or no is a strip of two that shows both, so what "no" does can be
  seen.
- Show choices as pictures where a picture says it, and words where it
  doesn't. Don't mix the two in one strip.
- Too many to show at once: a drop-down (`segmented::drop_down`), or a
  stepper for numbers, which `chooser` makes by itself.

## The details on the right

The details of what's selected follow the same rules, 280 px wide, so names
take 66 px (`details_card::detail_row`):

- The first card is named for the thing (**U2**, **Track**, **Via**), with its
  net at the right of the heading. A part of it picked (a pad, a piece of the
  track) has the next card, then Actions, then facts (Electrical), then lists
  (corners, folded at first), and what's
  about the whole board last.
- A place is one row, X then Y with a comma between, and a size one row with ×
  (`details_card::pair_row`). A number's unit is quiet, after its box.
- More than four layers beside a name are a stepper (`details_card::layer_pick`).

## Lists

- Rows are small text, 22 px high, the whole row clickable.
- The row in hand is pale blue. One thing at the right of a row at most: a
  number or an eye.
- A long list scrolls in its card (`scroll_box`), or folds in groups.

## Words

- No standing hints. How something works goes in its tooltip, as a name and
  what it does: "Dim: the other layers faded".
- A control that can't be used is faint, and its tooltip says why
  (`Look::Off` for an action).
- What came of an action shows for a few seconds, then goes (`note_fade`).
- Facts that can't be changed here are a quiet line at the foot of the card.
  In rows they look like settings. A card of nothing but facts (a track's
  Electrical) may have a row each, as plain text with no box.

## Colour

- The panel is black, white and grey. Blue is for what's chosen or going, and
  pale red for what's wrong.
- Other colours are only the board's own: a layer's swatch, say, always in
  the theme in use, and the sheet's net colours.

## Before it's done

- It fits 300 px wide with nothing cut off, and the usual rows show without
  scrolling.
- Every picture has a tooltip, and a button that's only a picture also has a
  name for VoiceOver (`action_icon` and `icon_button` give it one).
