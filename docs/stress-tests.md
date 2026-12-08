<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Stress tests

`tests/stress.rs` runs at three strengths (`COBNEO_STRESS=weak`, the
default; `medium`; `strong`). All three were run on 2026-12-06 and pass.

| | weak | medium | strong |
|---|---|---|---|
| Sources damaged at random (lines dropped, swapped, words and characters changed, COPY statements put in) | 3,000 | 40,000 | 400,000 |
| Generated programs with loops, tables, branches and paragraphs, sentences and NEXT SENTENCE, EXIT PARAGRAPH, INITIALIZE, STRING, FUNCTION MOD, reference modification (by numbers and by items), literals in hexadecimal notation, a table of OCCURS DEPENDING ON and LENGTH OF, over zoned, packed, binary and numeric-edited items, run with the monitor | 150 | 2,000 | 20,000 |
| Of those, also compiled and run by GnuCOBOL | 12 | 80 | 400 |
| Generated programs that write a file and read it back, about half of them writing a file of records of varying length as well (and most of those reading it back), run with the monitor | 75 | 1,000 | 10,000 |
| Of those, also compiled and run by GnuCOBOL | 6 | 40 | 200 |
| Generated programs that make an indexed file and read, write, rewrite or delete in it by key (about a third of them with an alternate key too), run with the monitor | 75 | 1,000 | 10,000 |
| Of those, also compiled and run by GnuCOBOL | 6 | 40 | 200 |
| Generated programs with an UNTRUSTED record, VALIDATE and a discriminated REDEFINES, run with the monitor | 75 | 1,000 | 10,000 |
| Of those, also compiled and run by GnuCOBOL | 6 | 40 | 200 |
| Programs cut into copybooks at random, compared with themselves whole | 150 | 2,000 | 20,000 |
| Programs put into sections at random, compared with themselves without | 150 | 2,000 | 20,000 |
| Of those, also compiled and run by GnuCOBOL | 12 | 80 | 400 |
| Numeric-edited PICTUREs made at random, ten numbers moved into each that has no note for GnuCOBOL, written both ways | 150 | 2,000 | 20,000 |
| Lines of the long program | 3,138 | 31,327 | 153,462 |
| Depth of nesting tried | 40 | 150 | 2,000 (refused at 200) |
| Elements of the large tables | 10,000 | 250,000 | 1,000,000 |

- **Fuzzing.** Every damaged source gets a translation or an error with
  a line; none makes COBOL Neo panic, and no translation makes the
  reference interpreter panic. The damage includes COPY statements,
  with and without REPLACING, of copybooks that are sound, damaged,
  missing, or copy themselves, and literals in hexadecimal notation,
  sound and not. At strong: 47,972 translated, 352,028
  refused, 0 panics.
- **Soundness.** The reference interpreter records what a run does:
  stores that drop digits, reads of storage never set, FILE STATUS left
  unread. For each generated program, every such event must have been
  reported by NEO1 or NEO5 on that line; no subscript may leave its table,
  and no reference modification its item, without a generated check
  stopping the run; and GnuCOBOL must display what the interpreter
  displays. A STRING that drops characters with no ON OVERFLOW counts
  as a lossy store. At strong, 23,640 lossy stores and 76,277 reads of
  unset storage were seen in 20,000 programs, and every one had been
  reported; 10,311 runs were stopped by a generated check, none ran
  outside a table or an item. Of the 20,000, 8,245 have a NEXT
  SENTENCE, 12,554 a FUNCTION MOD, 3,785 move a number into a
  numeric-edited item, and 6,950 have a literal in hexadecimal
  notation (13,716 such literals, of one to five bytes taken at
  random from all 256, moved, compared, displayed, strung, after ALL
  and in an EVALUATE). Every program has a table of none to six
  characters DEPENDING ON an item, which is at times not set and at
  times past the six; 7,794 refer to a group above the table (moved
  into and out of, compared, displayed, strung), and in 340 runs the
  check written for the object stopped the run. A group taken at a
  length its object does not allow stops the interpreter with an
  error, which fails the test: none did. 1,335 have a LENGTH OF. This
  shows the checks did not miss what
  these runs did. It does not show they miss nothing: a run covers the
  paths it takes. Four changes that make the checks wrong for a
  reference modification by an item (a store counted as setting all it
  can reach; a read counted for no more than it is sure to take; no
  check generated for the length; a start one past the item let
  through) were tried, and this test caught each. Six were tried for
  STRING. This test caught two (a STRING always taken to fit; its
  POINTER not read). The other four it did not catch in 2,000
  programs, and `tests/string.rs` did: a field that goes up to a
  delimiter counted as moved whole, characters whose number an item
  gives counted as all of them, and what was known of the receiver, or
  of the POINTER, left standing. For two of these (the characters
  numbered by an item, and what was known of the receiver) no test
  caught the change when it was tried; the tests were written then.
  Five were tried for numeric-edited items, NEXT SENTENCE and FUNCTION
  MOD. This test caught three: a store into an edited item not held
  against its PICTURE, at weak and at medium; and, at medium but not
  at weak, what a NEXT SENTENCE carries on not taken up after the
  period, and the interpreter going on after END-IF. `tests/edited.rs`
  caught the first of these, `tests/checks.rs` the other two. The two
  it did not catch in 2,000 programs are of FUNCTION MOD: its greatest
  result taken for one less than it is, and a second argument that can
  be zero not reported (the generated programs give it a literal
  there). `tests/checks.rs` caught both.
  Three were tried for literals in hexadecimal notation. This test
  caught two at weak: such a literal counted as one character (a
  STRING that drops characters was not reported, in the 50th program),
  and the high bit of each byte dropped (GnuCOBOL displays something
  else, in the 9th). The third it did not catch at weak: the checks
  going by the digits written and not by the characters they stand
  for. `tests/checks.rs` and `tests/switches.rs` caught that one.
  Three were tried for OCCURS DEPENDING ON. This test caught one at
  weak, in its fifth program: no check written for the object (the
  interpreter stops, at a length nothing defines). The other two it
  did not catch at weak: a store into a group above the table counted
  as setting all the group can reach, and a group that holds its own
  object received into at the length the object gives, where the
  Language Reference has its longest (the generated programs keep the
  object in another record). `tests/odo.rs` caught both, and the
  written program of `tests/differential.rs` the second.
- **Soundness with files.** The second kind of generated program writes
  none to three records and reads them back in one of twelve ways (a
  loop on the status, AT END, READ INTO, GO TO, EVALUATE of the status,
  reads with no test at all, and loops and tests on a switch of the
  program's own, some of them made wrong on purpose: the switch put
  back, another READ in between, no look for an error), then uses the
  record. In two of the twelve the READ is in a paragraph of its own
  that makes a result of the status and sets the switch from the result,
  each step written with care or not: an error taken for a record, the
  result set at the end of the file only, an error answered by STOP RUN,
  by CEE3ABD, or not at all, the record used outside the test. Every
  read of a
  record that no READ filled, and every FILE STATUS left unread, must
  have been reported by NEO5 or NEO6. Some programs hand a status on or
  show it where others test it (a MOVE or a DISPLAY of it, of the group
  it lies in, of one of its characters), and some store into it or read
  what lies beside it, which is no look: a status read in the line
  after the statement that set it must not be reported. At strong,
  10,492 such reads and 27,400 statuses left unread were seen in 10,000
  programs, and every one had been reported; 3,971 statuses were handed
  on or shown and none of those was reported; of the 1,621 programs
  that go by a switch set from a result, 383 had nothing for NEO5 to
  report. About half of the programs (4,944) also write a file of
  records of varying length, two to eight characters as an item says,
  before anything else: the record set whole, in part or not at all,
  the item to a number from none to eight or not at all, every status
  shown. A WRITE reads the item and that much of the record, and what
  of them had no value is among the reads above; 2,325 WRITEs were
  answered with 44, a length the file has not; and where such a
  program was also run by GnuCOBOL (200 of the 10,000 were, with this
  file or without), the file it leaves is the same, byte for byte.
  Most of them (3,956) then write one record more and read the file
  back, using the record as long as its length says, whole, whole
  under "00" alone, after the length was changed, and by INTO; 3,407
  records read were shorter than their description, which is "04"
  here and "00" under GnuCOBOL, so what is shown goes by "00 or 04"
  and never by the status alone. Some open it I-O and rewrite what
  they read where it has the eight characters of the description
  (1,729 records rewritten); a shorter record GnuCOBOL does not
  rewrite (the twenty-fifth of the differences), which
  `tests/varying.rs` and `tests/gnucobol_differences.rs` hold to, and
  where a REWRITE at another length was taken to succeed, those two
  caught it and this test did not. Every read past a length was among
  the reads above, and reported. Two changes that make the writing
  wrong were tried, and this test
  caught both at weak, as `tests/varying.rs` did: a WRITE taken to
  read neither the item nor the record (in its second program), and a
  record written whole whatever the item says (in its tenth, by the
  file GnuCOBOL leaves). Three were tried for the reading, and this
  test caught each at weak, as `tests/varying.rs` did: a READ taken to
  fill the whole record (in its eleventh program), the length still
  believed after it was stored into (in its forty-second), and a
  record shorter than its description answered with "00" (in its
  eighth). Its first run at medium found the twenty-fourth of
  [the differences](gnucobol-differences.md): a program in which every
  WRITE was refused, then read back. Four changes that make NEO6 wrong were tried (any read taken
  for a look at every status; a store taken for a look; characters that
  a start or a length can reach, but need not, taken for a look; a CALL
  that finds no program taken to have read what it was to pass): this
  test caught the first two, and `tests/checks.rs` all four. Four
  changes that
  make the checks wrong here (what both ways have set taken from one
  way only; a store into the switch, or another READ, not ending what
  the switch said; VALUE believed in a program that goes back) were
  tried, and each was caught: the first three by this test and by
  `tests/switches.rs`, the last by `tests/switches.rs` alone, since
  these programs all end the run.
- **Soundness with indexed files.** The programs of a third kind make
  an indexed file of none to three records (in order, or seldom not) and
  then read it by key, write, rewrite or delete in it, or read it
  through: with the key set or not, the record whole or not, the status
  looked at or not, INVALID KEY written or not, and for some no FILE
  STATUS at all. Every read of a key or of a record that has no value,
  and every FILE STATUS left unread, must have been reported by NEO5 or
  NEO6. About a third of the programs have an alternate key, and some
  of those read by it. At strong, 9,180 such reads and 26,429 statuses
  left unread were seen in 10,000 programs, and every one had been
  reported; 200 of the programs that read nothing unset were also run
  by GnuCOBOL, and displayed the same. The first run of this test found
  a finding given for the wrong line: a key with no value was reported
  where the RECORD KEY clause stands, not at the READ. Its first run
  with alternate keys found the thirteenth of
  [the differences from GnuCOBOL](gnucobol-differences.md). A READ by an alternate key made to read the RECORD KEY instead
  was not caught here, where both are reported at the same line, and
  was by `tests/indexed.rs`.
- **Soundness of NEO3 and NEO4.** The third kind loads an UNTRUSTED
  record and storage under a discriminator from literals, some of them
  not valid, and reads both in and out of VALIDATE, IF, EVALUATE, loops
  and performed paragraphs, with stores and GO TO in between. The
  interpreter keeps, byte by byte, what a VALIDATE has passed and
  nothing has stored into since, and which discriminators an IF or
  EVALUATE now running tests. Every use of an item not passed, and every
  read of a view with its discriminator untested, must have been
  reported by NEO3 or NEO4; and where a run takes for a number what is
  not one, NEO3, NEO4 or NEO5 must have spoken at that line. At strong,
  12,192 such uses and 12,500 such reads were seen in 10,000 programs,
  and 1,284 runs met digits that were not digits; every one had been
  reported. Three holes made in the checks on purpose (a store that
  leaves an item validated, an INVALID branch taken as validated, a
  discriminator still tested after its IF) were each found by this test
  within the first ten programs.
- **COPY.** A program is cut into copybooks: runs of its lines are taken
  out at random and a COPY left in their place, twice over, so that
  copybooks come to hold COPY statements; half of the copybooks have a
  word changed for a stand-in that REPLACING puts back. The programs are
  those of the three generators above and the written ones. Cut and
  whole, a program must be translated to the same COBOL, with a source
  map that leads to the same lines, the same findings at the same lines,
  and the same run with the same events seen at the same lines; or be
  refused for the same reason at the same line. (The message of a
  generated subscript check names its line, and so differs: `44` whole,
  `8 of CUT3` cut.) At strong, 20,000 programs were cut into 78,253
  copybooks, 29,036 of them copied with REPLACING and 15,922 from inside
  a copybook; 19,841 were translated alike, with 375,476 findings, and
  159 refused alike. This shows that COPY changes nothing where the text
  is the same. It says nothing of text that REPLACING makes differ in
  more than one word, which the 15 phrases of `tests/copy.rs` cover.
- **Sections.** Section headers are put before paragraphs of a program
  at random (a header has no statements, so nothing changes), and where
  a section came to hold one paragraph, PERFORM and GO TO of that
  paragraph are turned to name the section, which is the same; and
  where such a paragraph is then performed only as its section, its
  EXIT PARAGRAPH statements are turned into EXIT SECTION, which there is
  the same too. With
  sections and without, a program must have the same findings at the
  same lines and the same run with the same events; some are compiled
  by GnuCOBOL as well, which must take the sections the same way. At
  strong, 20,000 programs were put into 37,712 sections and 15,240
  PERFORM and GO TO statements turned; 19,513 came out alike, with
  372,975 findings, 171 were refused alike, and 400 agreed with
  GnuCOBOL. (The other 316 were left as they are: they have sections
  already, or no paragraph.) This found one thing: a loop that performs
  a section did not see through the empty header to what the paragraph
  stores, and reported a read of a table the loop had filled.
- **Read again.** GnuCOBOL is given only some of the generated programs
  (400 of 20,000 at strong). So the translation of every generated
  program of the four soundness tests, and of every damaged source that
  gets a translation and whose run ends, is also given back to COBOL
  Neo as a source. It must be read; and in the reference interpreter it
  must display what the program displays, end as it ends and leave the
  files it leaves. Both runs are the interpreter's, so this says
  nothing of GnuCOBOL: it says that what COBOL Neo wrote is read as
  what was meant. The generators write a statement closed by its END-
  word as the last before a NOT phrase, inside ON SIZE ERROR, AT END
  and INVALID KEY. At strong, the translations of 50,000 generated
  programs and of 47,660 damaged sources were read again, and none did
  anything else than its source. Thirty-seven more damaged sources are left
  out of that count: in each, a check COBOL Neo wrote met a binary
  item that held more than its PICTURE has digits for (the object of a
  table DEPENDING ON it, given a value through its group) and stopped
  the run, as it does under GnuCOBOL; read again, that check is a
  statement like any other, and the interpreter stops at it as at any
  read of such an item (see [The COBOL it writes](writing.md)). They
  came to light on 2026-12-06, when a written program with such an
  object joined the sources that are damaged; before that no damaged
  source had come to this. With the error of 1.0.0 put back (a
  statement left open before a NOT phrase), six tests fail at the weak
  strength: the written program, the soundness tests without files,
  with files and with indexed files (the first of these by its seventh
  generated program), the programs put into sections, and the damaged
  sources (13 of 342).
- **Edited PICTUREs.** Numeric-edited PICTUREs are made at random (a
  sign first, last, floating, CR or DB; a currency symbol by itself or
  floating; Z, * and 9; a decimal point; comma, B, 0 and / among them),
  and ten numbers that fit are moved into each. Where COBOL Neo has no
  note for GnuCOBOL at the item, GnuCOBOL must write what the reference
  interpreter writes. At strong, of 20,000 PICTUREs 12,840 have no
  note, and the 128,400 numbers moved into them came out the same. The
  others have a note, some for more than one thing: 1,447 a sign
  before the currency symbol, 343 a comma before the first digit,
  5,731 a 0 or a / in the string, 172 a comma or a B after the point,
  125 a floating currency symbol up to a sign. With each of these five
  notes taken out in turn the test fails: four of them at weak, and
  the first, made as narrow as 1.1.0 had it, at medium. This holds for
  numbers that fit; of those that do not, see the nineteenth of
  [the differences](gnucobol-differences.md).
- **Scale.** The long program is checked and translated in about 12
  seconds at strong (153,462 lines), and run in about 2, when this test
  runs alone.

What these tests found, all since put right: a paragraph that performs
itself was not reported, and brought the interpreter down; a store that
does not happen (ON SIZE ERROR, a zero divisor) was taken to have given a
value; a divisor that can be zero, and a loop counter too small for its
loop, were not reported; a subscript known to be always outside its table
got a finding but no check; a loop with nothing in it never reached the
interpreter's limit; nesting had no limit; the sixth of
[the differences from GnuCOBOL](gnucobol-differences.md); a FILE STATUS left unread inside a loop was hidden by
one left unread before the loop; a VALIDATE of a record never set was
not reported as reading it; a numeric item of an unvalidated record
could be compared, and the run then took for a number what was not one;
and a paragraph that performs itself from inside many nested statements
ran the interpreter out of stack before the limit on PERFORM stopped it
(the interpreter now counts statements one inside the other, and runs on
a stack of its own). And, when EXIT SECTION was added: the interpreter
came back from a PERFORM of a paragraph that an EXIT SECTION had left,
where GnuCOBOL, and the Language Reference, run on past it.

And on 2026-12-06, when the generators were changed and translations
were first read again, two things, both of them in 1.0.0 and 1.0.1. A
loop through a whole table was taken to have filled it by a COMPUTE or
a DIVIDE whose divisor may be zero, a statement that then stores
nothing; a later read of the table was not reported, and the 9,546th
generated program at strong made such a read. And VALIDATE of a record
with two numeric items of one name wrote two tests that name neither:
GnuCOBOL refuses the translation as ambiguous, and so did COBOL Neo,
reading it again (9 of 44,317 damaged sources at strong). Such a
VALIDATE is now refused.

And the same day, after 1.1.0 was out, the PICTUREs made at random:
four differences from GnuCOBOL 3.2 that 1.1.0 neither lists nor notes
(the sixteenth to the nineteenth of
[the differences](gnucobol-differences.md)), and one that it lists too
narrowly (the fourteenth). Of the first 3,000 PICTUREs GnuCOBOL wrote
881 otherwise than the reference interpreter for some number. Each
kind was held against the Language Reference, and in each the
interpreter writes what it says; so nothing was changed in what COBOL
Neo writes or runs, and the notes, this list and the tests were.

What they did not find: the statement left open before a NOT phrase
(see [The COBOL it writes](writing.md)), which was in 1.0.0 and made a translation
do what its source does not. The generators wrote no statement closed
by its END- word inside ON SIZE ERROR with a NOT phrase after it, so no
generated program had the shape, and of the generated programs only
some are run under GnuCOBOL. It was found by reading what is written
for STRING. A written program now holds it, the generators write the
shape, and every translation is read again (above).
