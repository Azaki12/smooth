# Words in a picture, and stacked islands

Agreed on 29 December 2026.

## Choosing words in a picture

- The button with the letters opens the picture large in the middle of the screen, from Win+V, the floating clipboard and a screenshot in the pill.
- Drag across words, two clicks for a word, three for a line. *Copy* (Ctrl+C) takes what is marked, *Copy all* everything. The wheel moves, Ctrl and the wheel zoom.
- A right-click on the button still copies everything at once.
- The reading stays on the PC.

Considered: a list of the lines to tick (loses where they are in the picture), and marking right in the small preview (too small to hit a word). Marking in a large picture is what people know
from their phone.

## Stacked islands

- By default the islands stand in a row. A held island that is lifted over another one is stacked on it; its height says which row. Up to four rows.
- Stacked islands keep their size and share the place of the widest. Dragged to the side, an island stands alone again.
- The strip for the bar grows by one row for each level, once the island is let go.
- At the left and the right, "over" means further into the screen.
- Panels open beyond all rows. A panel that grows out of its island takes the place of the ones over it while it is open.
- An island that is switched off and on again returns to its stack.
- Kept in `bar.stacks`, encrypted with the other settings.

Considered: smaller islands that fit two into the height of the bar (hard to read and to hit), and one island that shows its neighbours only on hover (nothing to see at a glance).
