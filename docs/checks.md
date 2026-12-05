<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# The eight checks

Each finding gives its line, the reason, and a way to put it right.

1. **NEO1, silent truncation.** MOVE, COMPUTE, ADD, SUBTRACT, MULTIPLY and
   DIVIDE where the receiving item can lose integer digits, fraction
   digits, or a sign. The range of every operand is worked out from its
   PICTURE, from literals, and from tests the program has made
   (`IF N < 99`). Fraction digits may be dropped with `ROUNDED` (a `MODE`
   included) or `TRUNCATED`; integer digits with `ON SIZE ERROR` or
   `TRUNCATED`; a sign with `TRUNCATED`. `ROUNDED` alone does not excuse
   an overflow, nor `ON SIZE ERROR` a lost fraction. Also here, as losses
   nobody is told of: a divisor that can be zero with no ON SIZE ERROR
   (nothing is stored, and the receiver keeps what it held), and the
   counter of PERFORM VARYING that its BY step can carry past what it
   holds (a PIC 9 counter never passes 9, and `UNTIL I > 9` never ends),
   and a STRING whose sending fields may not fit its receiver, with no
   ON OVERFLOW (the characters that do not fit are dropped). A number
   moved into a numeric-edited item is held against its PICTURE in the
   same way. And a second argument of FUNCTION MOD that can be zero,
   which the Language Reference has that it must not be.
   Ranges are kept for items with fractions too, so a `RANGE` or a test
   on a rate or an amount counts, and `IS NEGATIVE` and its kind are
   tests against zero.
2. **NEO2, control flow.** GO TO, ALTER, NEXT SENTENCE and PERFORM ...
   THRU; a PERFORM that leads back into a paragraph still being
   performed (COBOL does not define a PERFORM that performs itself); and
   a PERFORM VARYING whose statements store into its own counter.
3. **NEO3, unvalidated input.** An item of an `UNTRUSTED` record used as
   the source of a MOVE, in arithmetic, or as a subscript before
   `VALIDATE` has passed it. So is a numeric item in a comparison (a
   relation, IS ZERO, a level-88 name, EVALUATE): the comparison takes its
   digits for a number, and COBOL does not say what happens when they are
   not digits. Looking at it is allowed: DISPLAY, IS NUMERIC, a comparison
   of text. A new READ, or any store into the record, makes it unvalidated
   again. One way out is left open: `WRITE record FROM` the unvalidated
   record, whole, so that what is turned away can be kept.
4. **NEO4, discriminated REDEFINES.** With
   `REDEFINES x DISCRIMINATED BY item`, either view of the storage read
   outside an IF or EVALUATE that tests the item. Storing is not reading.
   Storing into the discriminator closes the branch.
5. **NEO5, uninitialised read.** An item read on some path before
   anything stored into it, and with no VALUE. Followed byte by byte, so a
   group with one unset FILLER is found, and a REDEFINES shares what was
   stored. A store that may not happen (a result too large with ON SIZE
   ERROR, a divisor of zero) is not taken to have given a value. Nor is a
   READ taken to have filled its record, or the item of INTO: at the end
   of the file, or after an error, it has not. The record counts as read
   where the program has made sure: under NOT AT END, or where the FILE
   STATUS is known to be "00" (tested directly, by a condition name, by
   EVALUATE, or because every other value has stopped the run); or where
   a switch of the program's own says so. A switch is an elementary
   item, outside any table, that is given literals (by MOVE, or SET of a
   condition name; ZERO and SPACE count as literals) and tested against
   them (by = and NOT =, a condition name of one value, or EVALUATE).
   Where two ways through the program come together, one on
   which the switch was given a value and the other not, the checks keep
   what was set on that way as true whenever the switch holds that value.
   So a switch that the AT END of the READ sets is followed, and one set
   under a test of the FILE STATUS, and one set from another switch,
   through the paragraphs that are performed. What a switch said is over
   once anything is stored into it, and of a record once the file is read
   again; a switch set in AT END alone says nothing while the FILE STATUS
   could tell of an error. VALIDATE reads the numeric items it tests.
6. **NEO6, unchecked FILE STATUS.** After OPEN, READ, WRITE, REWRITE or
   CLOSE, the status item not looked at before the next such statement
   sets it again or the program ends. A statement that reads the item has
   looked at it: a test of it, a MOVE or a DISPLAY of it or of a group it
   lies in, a copy of it given to a called program. A store into it has
   not, nor has `AT END` or `INVALID KEY`, nor has a CALL that is handed
   its storage BY REFERENCE. A file with no FILE STATUS at all is
   reported once.
7. **NEO7, subscript range.** A subscript that is always outside its
   table is a finding (and at `warn`, where the program is translated all
   the same, it gets the check too). One that cannot be decided gets a
   range check in
   the generated COBOL (a note, not a finding); in range it changes
   nothing, out of range it displays a message and stops with
   RETURN-CODE 16. Where no check can be placed (the subscript is in the
   right side of AND or OR, a WHEN, or the condition of a loop) that is a
   finding. The start and the length of a reference modification are
   treated the same way where they are items: `name(start:length)` must
   lie within the characters of `name`.
8. **NEO8, mismatched MOVE.** Alphanumeric items, groups, alphanumeric
   literals and figurative constants other than ZERO moved to numeric
   items; numeric items and literals moved to alphanumeric items or
   groups.

The checks follow control as COBOL does: falling through paragraphs, into
performed ones (with what is known at each PERFORM), round loops, along
GO TO, and where ALTER can send one.

What they do not do, in 1.0:

- NEO5 errs on the side of reporting. A table counts as holding values
  only where that is sure: an element stored through a literal subscript;
  the same element again while its subscript has not changed; or every
  element, after a loop that goes FROM 1 BY 1 (or FROM n BY -1) through
  the whole table and stores into it on every round, not under a
  condition, by a statement that is sure to store: not by arithmetic
  with ON SIZE ERROR, with a divisor that may be zero (the statement
  then stores nothing) or with rounding that is PROHIBITED. A loop
  bounded by a data item, or a table filled by
  statements scattered over paragraphs, is reported though it may be
  sound. A loop that may run no times is not taken to have assigned
  anything.
- NEO5 knows a READ found a record through NOT AT END, the FILE STATUS, or
  a switch (see the fifth check). A switch kept some other way is not
  followed: a counter, a value computed, an item of a table, a value
  tested by < or >, a condition name of several values, two switches
  that tell only together. The record is then reported where it is used,
  though the program may be sound; so is one whose file has a FILE STATUS
  that it never tests for an error. What VALUE gave a switch counts only
  in a program that always ends the run: one that has GOBACK, or can run
  off its end, goes back to a caller and is entered again with its
  storage as it left it, so there a switch is known only from where a
  statement sets or tests it.
- NEO1 does not look at the item named by REMAINDER, and does not report
  alphanumeric data cut on the right.
- NEO4 asks only that the discriminator is tested, not which value
  belongs to which view.
- VALIDATE tests numeric items only (`IS NUMERIC`, then `RANGE`).
  Alphanumeric items pass as they are. Storage that is redefined is not
  covered by VALIDATE of the record around it: validate each view under
  the test of its discriminator. VALIDATE of data in a table is refused.
  So is VALIDATE of a record with two numeric items of one name that
  the names of their groups do not tell apart: VALIDATE becomes a test
  of each item by its name, and COBOL has no name for either.
- A statement that stores into an item and uses it as a subscript further
  on in the same statement is checked with the value before the store.
