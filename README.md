<!-- SPDX-License-Identifier: AGPL-3.0-only -->
```text
  ____   ___   ____    ___   _        _   _  _____   ___
 / ___| / _ \ | __ )  / _ \ | |      | \ | || ____| / _ \
| |    | | | ||  _ \ | | | || |      |  \| ||  _|  | | | |
| |___ | |_| || |_) || |_| || |___   | |\  || |___ | |_| |
 \____| \___/ |____/  \___/ |_____|  |_| \_||_____| \___/
```

# COBOL Neo

COBOL Neo is a superset of COBOL. It reads existing COBOL as it is, checks
the places where COBOL lets a mistake through without a word, and writes
plain COBOL: the same names, laid out to be read, with nothing of COBOL
Neo's needed to run it.

This is version 1.1.1: 1.1.0 with its notes and this README put right
where GnuCOBOL 3.2 writes a numeric-edited item otherwise than the
Language Reference has it (the fourteenth and the sixteenth to the
nineteenth of "Where GnuCOBOL 3.2 and the reference interpreter
differ"). What it reads, and the COBOL it writes, are those of 1.1.0.
Since 1.0 it reads more of the COBOL that is
there: COPY, sections, binary items, CALL with the LINKAGE SECTION,
indexed files with alternate keys, ACCEPT, INITIALIZE, STRING,
reference modification, numeric-edited items, EXIT PARAGRAPH, NEXT
SENTENCE, FUNCTION CURRENT-DATE and FUNCTION MOD. It covers a part of
COBOL, named below, and that part is still narrower than most COBOL in
use: of the 19 batch programs of one public application, it reads nine
(see "Real programs"). UNSTRING, INSPECT, SEARCH, the other intrinsic
functions, variable-length records and embedded SQL, among others, are
not read. The three errors put right in 1.0.1 and 1.0.2 are put right
here too (see "The COBOL it writes" and the end of "Stress tests").
Anything outside it is refused with its line, never passed through
unread.
It has been verified with GnuCOBOL 3.2 only. **It has not been run against
IBM Enterprise COBOL, nor against the Fujitsu or Hitachi compilers.**

## What it looks like

An old program, unchanged ([examples/old.cbl](examples/old.cbl)):

```cobol
       01  PRICE               PIC 9(5)V99 VALUE 12345.67.
       01  SHORT-PRICE         PIC 9(3).
       01  CODE-X              PIC X(3) VALUE "12A".
       01  SLOT-NO             PIC 9(2).
       01  SLOTS.
           05  SLOT            PIC 9 OCCURS 5 TIMES VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE PRICE TO SHORT-PRICE.
           MOVE CODE-X TO SLOT-NO.
           MOVE 1 TO SLOT (SLOT-NO).
           GO TO MAIN-PARA.
```

`cobneo build examples/old.cbl` translates it, and says what it saw (one
of the two findings on the first MOVE is left out here):

```text
examples/old.cbl:14: warning[NEO1]: PRICE (PIC 9(5)V99) can reach 99999.99, but SHORT-PRICE (PIC 9(3)) holds 3 integer digits: the high-order digits are dropped without notice
    fix: widen SHORT-PRICE, or write TRUNCATED after SHORT-PRICE to drop the digits on purpose
examples/old.cbl:15: warning[NEO8]: CODE-X (PIC X(3)) is moved to the numeric item SLOT-NO (PIC 9(2)): its characters are taken for digits without being checked
    fix: test it first (IF CODE-X IS NUMERIC), or describe the data as numeric where it is defined (REDEFINES with a 9 picture)
examples/old.cbl:16: note[NEO7]: subscript SLOT-NO of SLOT is not known to be within 1 to 5; a check is generated before this statement
examples/old.cbl:17: warning[NEO2]: GO TO MAIN-PARA: control leaves here and does not come back
    fix: use PERFORM for a call, an inline PERFORM ... END-PERFORM for a loop, or IF / EVALUATE for a branch
examples/old.cbl: 0 errors, 4 warnings, 1 note
```

The COBOL it writes is the program again, with the one check it could not
make while reading:

```cobol
           MOVE PRICE TO SHORT-PRICE.
           MOVE CODE-X TO SLOT-NO.
           IF SLOT-NO < 1 OR SLOT-NO > 5
               DISPLAY "COBOL-NEO: subscript SLOT-NO is outside "
                   "1 to 5 of SLOT (source line 16)"
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           MOVE 1 TO SLOT(SLOT-NO).
           GO TO MAIN-PARA.
```

A new program can say more. [examples/payroll.neo.cbl](examples/payroll.neo.cbl)
marks itself `NEO`, its input record `UNTRUSTED`, and may not compute with
that record until `VALIDATE` has passed it:

```cobol
       PROGRAM-ID. PAYROLL IS NEO PROGRAM.
       ...
       01  HOURS-REC UNTRUSTED.
           05  HR-EMP-ID       PIC 9(4).
           05  HR-HOURS        PIC 9(3)V9 RANGE 0 THRU 200.0.
           05  HR-RATE         PIC 9(3)V99 RANGE 1 THRU 500.
       ...
           VALIDATE HOURS-REC
               INVALID
                   ADD 1 TO WS-BAD
                       ON SIZE ERROR DISPLAY "TOO MANY BAD RECORDS"
                   END-ADD
               NOT INVALID
                   COMPUTE WS-PAY ROUNDED = HR-HOURS * HR-RATE
                   ...
           END-VALIDATE.
```

## Using it

Build with Rust; COBOL Neo depends on nothing but the standard library.

```bash
cargo build --release
```

```text
cobneo check FILE [--level LEVEL]      run the checks, write nothing
cobneo build FILE [-o OUT.cob] [--map OUT.map.json] [--level LEVEL]
                                       translate to COBOL, with a source map
cobneo run FILE [CALLED...] [--level LEVEL] [--now "YYYY-MM-DD HH:MM:SS"]
                                       run in the reference interpreter;
                                       CALLED are the sources of the
                                       programs FILE can CALL; ACCEPT
                                       reads the standard input, and
                                       finds the date and time of --now
                                       (or the clock, in UTC)
cobneo cbom FILE... [-o BOM.json]      list calls to ICSF cryptography

-I DIR                                 (every command, may be repeated)
                                       where the copybooks of COPY are
--keep-gnucobol-behaviour              (check, build, run) see "The COBOL
                                       it writes"
```

Exit status: 0 done, 1 errors were reported (and nothing was written),
2 the command could not be run.

## The three levels

| Level | A finding of the eight checks is |
|---|---|
| `warn` (the default) | a warning; the program is translated |
| `strict-new` | an error in a program marked `NEO`, a warning elsewhere |
| `strict` | an error |

A program is marked with `PROGRAM-ID. name IS NEO PROGRAM.` (`IS` and
`PROGRAM` may be left out). Syntax errors and constructs outside the
supported range are errors at every level. A note (a range check COBOL Neo
generated for a subscript) is never an error.

## The eight checks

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

## The COBOL it reads

Fixed format (columns 1 to 6 ignored, an indicator in 7, text in 8 to 72),
the IBM Enterprise COBOL dialect. Columns 73 and after are not read, as
in any fixed-format COBOL; a line that has something there other than a
sequence number (text running on from column 72, more than one word of
eight characters, a period at its end, a quotation mark) gets a warning,
since the statement on it was cut. A tab character goes on to the next
multiple of 8 columns, as GnuCOBOL takes it; a line that a tab takes
past column 72 is cut like any other, and the warning says it was a
tab. Where what was cut off is missed (a period, the end of a PICTURE)
the error comes a line or more later, and names the line that was cut.

- **Structure.** One program in a file. IDENTIFICATION DIVISION with
  PROGRAM-ID; ENVIRONMENT DIVISION with FILE-CONTROL; DATA DIVISION with
  FILE SECTION and WORKING-STORAGE SECTION; PROCEDURE DIVISION with
  paragraphs and sections.
- **Sections.** `name SECTION.` in the PROCEDURE DIVISION, with
  statements before its first paragraph or without. PERFORM of a section
  runs it from its header to its last paragraph; THRU may name a section
  at either end; GO TO a section goes to its header; control falls from
  one section into the next as it does between paragraphs. Paragraphs
  may stand before the first section. A paragraph name may be used in
  more than one section: alone it means the paragraph of the section the
  statement is in, and `name OF section` (or `IN`) any other. NEO2 does
  not report the PERFORM of a section as it does a THRU.
- **COPY.** `COPY name [OF library] [SUPPRESS] [REPLACING a BY b ...].`
  anywhere a word may stand, in any division. The copybook is read in the
  place of the statement, and what it holds is checked and translated as
  if it were written there. REPLACING takes words, literals and
  `==pseudo-text==`, changes parts of words marked off by colons or
  parentheses (`:TAG:-NAME`), and follows the rules of the Language
  Reference: the phrases are tried in the order written at each word, the
  first that matches is carried out, and what it put in is not looked at
  again. A copybook may copy another; of COPY statements one inside the
  other only one may have REPLACING, and it holds for every copybook
  under it. A copybook that copies itself is refused. See "Copybooks"
  below for where they are looked for and how their lines are named.
- **Data.** Levels 01 to 49 and 77, and 88 (condition names, with THRU).
  PIC 9, S, V and X, up to 18 digits, and the PICTURE of a
  numeric-edited item (see below). USAGE DISPLAY, COMP-3
  (PACKED-DECIMAL) and BINARY (COMP, COMP-4), also on a group. VALUE.
  OCCURS n TIMES, nested. REDEFINES. Qualification with OF and IN.
- **Binary items.** BINARY, COMP, COMPUTATIONAL, COMP-4 and
  COMPUTATIONAL-4 are one usage. An item of 1 to 4 digits is two bytes,
  of 5 to 9 four, of 10 to 18 eight, the high-order byte first, negative
  numbers in two's complement, with no bytes added to align it: the
  layout of the Language Reference. A store is cut to the digits of the
  PICTURE, as the compiler does under its default TRUNC(STD), so the
  checks treat a binary item as any other numeric item: NEO1 reports the
  store that drops digits. `VALIDATE` tests that the value of a binary
  item is one its PICTURE has digits for (every pattern of its bytes is
  a number, but not every number fits), and then its RANGE. See "The
  COBOL it writes" for what GnuCOBOL needs to be told.
- **Files.** SELECT ... ASSIGN TO a literal or a name; ORGANIZATION
  SEQUENTIAL, LINE SEQUENTIAL or INDEXED; ACCESS MODE SEQUENTIAL, and
  for an indexed file RANDOM; RECORD KEY, and ALTERNATE RECORD KEY
  without DUPLICATES; FILE STATUS, in an item of two characters or a
  group of two. See "Indexed files" below.
  FD with RECORD CONTAINS n CHARACTERS, BLOCK CONTAINS, LABEL RECORDS,
  RECORDING MODE F, DATA RECORD.
- **Statements.** MOVE; COMPUTE (+ - * / and parentheses); ADD,
  SUBTRACT, MULTIPLY and DIVIDE with TO, FROM, BY, INTO, GIVING,
  REMAINDER, ROUNDED (and ROUNDED MODE IS ...), ON SIZE ERROR; IF;
  EVALUATE with one subject (THRU, NOT, ANY, OTHER, TRUE, FALSE); PERFORM
  of paragraphs and inline, with TIMES, UNTIL, VARYING, THRU, WITH TEST;
  GO TO; ALTER; OPEN, READ (INTO, AT END), WRITE (FROM), REWRITE, CLOSE;
  DISPLAY; STOP RUN; GOBACK; EXIT; CONTINUE; SET condition-name TO TRUE;
  INITIALIZE; STRING.
- **EXIT PARAGRAPH and EXIT SECTION.** EXIT PARAGRAPH goes to the end of
  the paragraph it stands in, and a PERFORM of that paragraph comes back
  from there. EXIT SECTION goes to "an unnamed empty paragraph" after the
  last paragraph of the section, in the words of the Language Reference:
  a PERFORM of the section comes back from there, and a PERFORM of a
  paragraph of the section, or of paragraphs that stop short of its end,
  does not: control runs on into what follows the section. GnuCOBOL does
  the same. NEO2 reports an EXIT SECTION that leaves such a PERFORM.
- **ACCEPT.** `ACCEPT item FROM DATE`, `DATE YYYYMMDD`, `DAY`, `DAY
  YYYYDDD`, `DAY-OF-WEEK` and `TIME` give a number of 6, 8, 5, 7, 1 and 8
  digits (the day of the week 1 for Monday, the time with hundredths of
  a second), moved to the item as MOVE moves such a number: NEO1 reports
  an item that holds fewer digits. `ACCEPT item` (or `FROM SYSIN`) takes
  a line of the system input and moves it as characters; the item must
  not be numeric, since the IBM compiler puts the characters into such
  an item as they are and GnuCOBOL makes a number of them. A line is
  what GnuCOBOL reads: up to the line feed, cut or filled out with
  spaces, and past the end of the input the item gets spaces. The
  Language Reference has it otherwise for z/OS (records are read until
  the item is full, and at the end of the input the item is left as it
  was); that is not followed. What ACCEPT puts into an UNTRUSTED record
  must pass VALIDATE like anything else in it.
- **INITIALIZE** of items, with no other phrase: every elementary item
  that has a name gets zero if it is numeric (in its own usage) and
  spaces if it is not. FILLER is left as it is, and so is what REDEFINES
  other storage, unless it is itself the item named. The checks count as
  set exactly what INITIALIZE sets: a record with a FILLER in it still
  has a part with no value afterwards.
- **Reference modification**, `name(start:length)` and `name(start:)`:
  those characters of an item of USAGE DISPLAY (or of a group), as an
  alphanumeric item of their own, to read and to store into; after
  subscripts and qualifiers too (`CELL(I)(2:2)`). The start and the
  length are whole numbers, or whole-number items with a number added
  or taken off (`TEXT(POS + 1:LEN)`). Numbers are checked against the
  size of the item when the program is read. Items are checked as
  subscripts are (NEO7): where what is known of them shows the
  characters lie within the item nothing is added, where it does not a
  check is generated before the statement, and the run stops there
  rather than read or store outside the item, which is what the
  Language Reference leaves undefined. With an item in it, a reference
  modification can be read anywhere and stored into by MOVE; the checks
  count as read all the characters it can reach, and as set only those
  it takes whatever the items hold. The checks know which characters of
  an item have a value, and characters of an UNTRUSTED record are as
  validated as the record.
- **STRING**, with `DELIMITED BY` SIZE, a literal, a figurative
  constant or an item after each group of sending fields, `INTO`,
  `WITH POINTER`, `ON OVERFLOW`, `NOT ON OVERFLOW` and `END-STRING`.
  The sending fields and the delimiters are characters: alphanumeric
  literals, figurative constants (one character each, none that begins
  with ALL), groups, alphanumeric items, and numeric items of USAGE
  DISPLAY that are whole numbers without a sign. The receiver is an
  alphanumeric item or a group; some of its characters, with the start
  and the length written out as numbers; an element of a table. Each
  field is moved whole, or up to the first place its delimiter is
  found; only the characters moved into are changed, and the rest of
  the receiver is as it was. The statement has overflowed when a
  character is to be moved and the pointer is past the receiver, or
  when the POINTER is below 1 or past the receiver as the statement
  begins; nothing more is moved then. A STRING that just fills its
  receiver has not overflowed: the Language Reference can be read
  either way there ("Executed when the pointer value ... exceeds a
  value equal to the length of the receiving field", and "no more data
  is transferred"), and this is how GnuCOBOL has it. Refused, because
  the Language Reference calls the result undefined: a sending field,
  a delimiter or the POINTER in the storage of the receiver (of all of
  a table, when one of them is in a table), and a POINTER that cannot
  hold the length of the receiver plus 1. Not read: a numeric item as
  the receiver, a signed item as a sending field (its last character
  holds the sign, and is not the same character on every system), and
  a receiver whose start or length is an item.
  To the checks the sending fields, the delimiters and the POINTER are
  read (NEO5). Of the receiver, the characters that are moved whatever
  the fields hold have a value afterwards (those of the fields
  DELIMITED BY SIZE that come first, with no POINTER), and no others:
  what a program writes after stringing 24 characters into an item of
  100 is reported, unless the item had a value before. What was known
  of the receiver and of the POINTER is known no longer. A STRING that
  can take more than its receiver has room for, with no ON OVERFLOW,
  is a NEO1: the characters are dropped and nothing says so.
- **FUNCTION CURRENT-DATE**, as what a MOVE moves, whole or with
  `(start:length)` written out as numbers: the 21 characters of the
  Language Reference, the date, the time to the hundredth of a second,
  and how far the time is from Greenwich. The interpreter has the time
  in UTC, and so gives `+0000` for the last five; GnuCOBOL gives those
  of the time zone it runs in, and the tests run it in UTC. The first
  16 characters are digits, and NEO8 lets them go to a numeric item. No
  other intrinsic function is read but MOD, and this one nowhere else.
- **FUNCTION MOD** of two whole numbers, each a number or an item of
  whole numbers, in arithmetic and in a comparison: the first less the
  second times the greatest whole number not above their quotient, so
  that it has the sign of the second (11 and 5 give 1; -11 and 5, 4; 11
  and -5, -4). The second "must not be zero": written out as zero it is
  refused; where an item that can be zero stands there NEO1 reports it,
  and the interpreter stops rather than give a result nobody defines.
  The checks know the result lies short of the second argument, so
  `COMPUTE I = FUNCTION MOD(N, 5) + 1` is a subscript from 1 to 5.
- **Numeric-edited items.** A PICTURE of 9 with Z or * (leading zeros
  written as spaces or asterisks), comma, B, 0 and / (put in where they
  stand), a period (the decimal point), + - CR or DB (the sign), and
  the currency symbol $; + - and $ also as a floating string (`$$$,$$9`,
  `---9`), which puts the one character before the first digit written.
  Up to 18 digit positions, USAGE DISPLAY. A number moved into such an
  item (a numeric item of any usage, a numeric literal, ZERO) is lined
  up on the decimal point, cut to the digit positions and written out
  as the PICTURE says; the 30 examples of the Language Reference come
  out as it shows them. Where every digit position is a Z or of a
  floating string, zero is written as spaces. What the PICTURE has no
  place for is dropped, and NEO1 reports it as for a numeric receiver:
  integer digits, fraction digits, and the sign where the PICTURE shows
  none. Such an item is characters: it is displayed, moved to an
  alphanumeric item or with the group it is in, compared as characters,
  strung, taken by its characters `(start:length)`. INITIALIZE moves
  ZERO to it. A VALUE is an alphanumeric literal or a figurative
  constant, "assigned without editing". With no VALUE it starts as zero
  written by its PICTURE, as GnuCOBOL has it, and is storage nothing
  has set all the same (NEO5).
  Refused as the Language Reference has it invalid: MOVE of SPACE to
  such an item (move SPACES to its group); the item as an operand of
  arithmetic, or as the receiver of STRING. Not read: P, and V with
  editing symbols; alphanumeric-edited items (`XXBXX`); BLANK WHEN
  ZERO; CURRENCY SIGN and DECIMAL-POINT IS COMMA; an edited item as the
  receiver of arithmetic (COMPUTE into a numeric item, and MOVE that);
  MOVE of characters to one, and MOVE of one to a numeric item
  (de-editing); ACCEPT and READ ... INTO one.
- **NEXT SENTENCE**, where the statements of an IF would stand: control
  goes on "after the closest following period", not after END-IF, and
  so out of every statement it stands in, a PERFORM ... END-PERFORM
  among them. NEO2 reports it, and says so where it leaves a loop. The
  checks follow it: what the rest of the sentence would have stored is
  not stored on that way.
- **RETURN-CODE.** An item every program has and none describes: `PIC
  S9(4) BINARY`, as the Language Reference has it, zero when a run
  starts. It is stored into and read like any such item (MOVE,
  arithmetic, IF, EVALUATE), and the checks treat it as one. At STOP RUN
  it is the exit status. There is one for the whole run: a called
  program finds what its caller had and leaves its own, so after a CALL
  it is whatever the called program left, and nothing known of it before
  is known. That the caller gets the called program's value is in the
  Language Reference ("RETURN-CODE", read 2026-12-05); what a called
  program finds on entry is not said there, and here it is what GnuCOBOL
  gives it. Where the two compilers lay it
  out differently, it is refused: DISPLAY of it, MOVE of it to an item
  that is not numeric (four digits to IBM, nine to GnuCOBOL), and passing
  it to a CALL (two bytes and four). A store of more than four digits is
  cut by IBM and kept by GnuCOBOL; NEO1 reports such a store.
- **Calls.** `CALL` of a literal or of an item that holds the name,
  `USING` items `BY REFERENCE` (the default) and `BY CONTENT`, and
  alphanumeric literals BY CONTENT; `ON EXCEPTION` (or `ON OVERFLOW`),
  `NOT ON EXCEPTION`, `END-CALL`; `CANCEL`. In a called program, the
  LINKAGE SECTION and `PROCEDURE DIVISION USING` its level-01 and
  level-77 items; GOBACK and EXIT PROGRAM. See "Called programs" below
  for what the checks take a CALL to do.
- **Conditions.** Relations in symbols or words, IS NUMERIC, IS POSITIVE /
  NEGATIVE / ZERO, condition names, AND, OR, NOT, parentheses, and
  abbreviated relations (`A = 1 OR 2`).

A name is a paragraph or data, not both. Statements inside statements,
and parentheses inside parentheses, are read 200 deep; deeper than that a
source is refused. A source is read, checked and translated on a stack
of its own, so that this depth does not hang on the stack of whoever
calls. One source carries out at most 10,000 COPY statements.
The reference interpreter runs statements 2,000 deep one inside the other
(through PERFORM, at most 200 of them) and stops with an error beyond
that.

COBOL Neo adds `NEO`, `UNTRUSTED`, `RANGE low THRU high`,
`VALIDATE ... INVALID ... NOT INVALID ... END-VALIDATE`,
`DISCRIMINATED BY`, and `TRUNCATED` after a receiving item. These words
are read by their place and are not reserved: COBOL that uses them as
data names is still read as COBOL.

## What it does not read

Each of these is an error naming the line; nothing is skipped silently.

- REPLACE; LEADING and TRAILING in COPY ... REPLACING; a PICTURE whose
  character-string is in another file than its word PIC; EXEC SQL, EXEC
  CICS; of CALL: BY VALUE, RETURNING, OMITTED, ADDRESS OF and LENGTH
  OF, and numeric literals and figurative constants as arguments; the
  LOCAL-STORAGE SECTION; ENTRY; RECURSIVE, EXTERNAL and GLOBAL; nested
  programs, and several programs in one source; DECLARATIVES, and
  sections with a segment
  number (`SECTION 50.`); EXIT PERFORM.
- USAGE COMP-1, COMP-2, COMP-5, INDEX, POINTER; IS NUMERIC of a binary
  item; an alphanumeric item in a group that is BINARY; the compiler
  options TRUNC(BIN) and TRUNC(OPT), under which a binary item holds
  more than its PICTURE says (a program that relies on them is read as
  if under TRUNC(STD), with no warning: COBOL Neo does not see compiler
  options); alphanumeric-edited pictures, P, and PIC A; SIGN,
  JUSTIFIED, BLANK WHEN ZERO, SYNCHRONIZED;
  level 66; OCCURS DEPENDING ON and INDEXED BY; more than 18 digits;
  VALUE on a group; hexadecimal and national literals.
- Relative files; of indexed files: ACCESS MODE DYNAMIC, START,
  ALTERNATE RECORD KEY WITH DUPLICATES, a key that is not USAGE
  DISPLAY, and more than one record description; variable-length
  records (RECORDING MODE V, RECORD VARYING), SORT and MERGE,
  WRITE ... ADVANCING, records of different lengths under one FD.
- ACCEPT from the console or any other name, and of a numeric item from
  the system input; UNSTRING, INSPECT, SEARCH, SET for indexes,
  MOVE CORRESPONDING, NEXT SENTENCE other than in place of the
  statements of an IF, GO TO ... DEPENDING ON, EVALUATE ... ALSO,
  exponentiation, intrinsic functions (but for CURRENT-DATE in a MOVE,
  and MOD), LENGTH OF, class tests other than NUMERIC, SPECIAL-NAMES;
  INITIALIZE with REPLACING or any other phrase; reference modification
  with a start or a length that is an expression other than an item
  plus or minus a number, or of an item that has OCCURS itself, or with
  an item in it as what ACCEPT, READ INTO, INITIALIZE or a CALL stores
  into.
- Free format; debugging lines, in a source or a copybook; a word
  continued over a line (literals may be continued).
- The dialects of the Fujitsu and Hitachi compilers.

Three things are read and left out of the output: the comment paragraphs
of the IDENTIFICATION DIVISION (AUTHOR and the like), SOURCE-COMPUTER and
OBJECT-COMPUTER, and UPON CONSOLE on DISPLAY.

Reserved words are refused as names. The list
([src/reserved.rs](src/reserved.rs)) is Appendix E, table 83 of IBM's
*Enterprise COBOL for z/OS 6.4 Language Reference*, SC27-8713-03, fourth
edition (28 June 2024 update), read on 2026-12-05: the 402 words marked
"Reserved" and the 52 marked "Standard only", which the compiler flags
with an S-level message, taken from the text of the PDF by a script. The
61 words marked "Potential reserved words" are accepted as names, as the
compiler accepts them (it gives an I-level message; COBOL Neo gives
none). VALIDATE is one of those 61; COBOL Neo's other words are not in
the table. Other releases of the compiler have not been read. GnuCOBOL
reserves more words than IBM does (VALIDATE among them); a program that
uses such a word as a name is translated, and GnuCOBOL then refuses the
result.

## Copybooks

**Where they are looked for.** In the directory of the source, then in
each directory given with `-I`, in that order. The name is tried as
written, in upper case and in lower case, alone and with `.cpy`, `.cbl`
and `.cob` in either case; a name given as a literal is a file name.
With `OF library` (or `IN`), the library is a directory of that name
inside those directories. This is how a copybook is found on a file
system; it is not how z/OS finds a member of a library (by the first
eight characters of its name, in the data sets of SYSLIB), and a name
that two members share after eight characters is two files here.

**A copybook that is not found is an error**, at the line of its COPY,
for every command. No COPY is passed over: a program is not checked,
translated or listed with a part of it unread.

**Lines.** A finding in a copybook names the copybook and the line
there, and the line of the source whose COPY brought it in:

```text
books/SHOW.cpy:2: warning[NEO1]: the sum can reach 100, but COUNTER (PIC 9(2)) holds 2 integer digits: the high-order digits are dropped without notice
    copied by main.cbl:13
    fix: widen COUNTER, or add ON SIZE ERROR, or write TRUNCATED after COUNTER to drop the digits on purpose
```

The lines of the source after a COPY keep their own numbers. So do
syntax errors and refusals inside a copybook, the source map, and the
messages that name a line (`source line 2 of books/SHOW.cpy`). Text that
REPLACING put in is on the line of the first word it replaced.

**The rules** are those of IBM's *Enterprise COBOL for z/OS 6.4 Language
Reference*, "COPY statement" and "Comparison and replacement rules", as
published at ibm.com/docs and read on 2026-12-05. Where COBOL Neo does
less: LEADING and TRAILING are refused; debugging lines are refused, in
copybooks as elsewhere; comments in a copybook are all carried over,
those inside text that was replaced too (the compiler drops those); and
the word COPY in a comment paragraph of the IDENTIFICATION DIVISION
(AUTHOR and the like) is taken for a COPY statement, where the compiler
takes it for part of the comment.

## Indexed files

An indexed file is read one record after the other in the order of the
keys (ACCESS MODE SEQUENTIAL), or by key (ACCESS MODE RANDOM): READ,
WRITE, REWRITE and DELETE, with `INVALID KEY` and `NOT INVALID KEY` on
the statements that look for a key, `AT END` on a READ that does not,
and `KEY IS` naming the RECORD KEY or an alternate key. The key is an
item of the record, of USAGE DISPLAY, and keys are ordered as
characters, whatever the item is described as.

An ALTERNATE RECORD KEY is another item of the record by which a record
is found: `READ file KEY IS` that item, in a file with ACCESS MODE
RANDOM. Only keys without DUPLICATES are read, so a value of one names
one record at most, and a WRITE or a REWRITE that would put a value
there twice is refused with status 22. An alternate key may not begin
at the character where the RECORD KEY or another alternate key begins
("ALTERNATE RECORD KEY clause" of the Language Reference, read
2026-12-06). Read one record after the other, the file comes in the
order of the RECORD KEY.

Each statement leaves the status the Language Reference gives it
("File status key", read 2026-12-05):

| Status | When |
|---|---|
| 10 | READ of the next record, at the end |
| 21 | WRITE of the next record with a key not above the one before; REWRITE of the record last read with its key changed |
| 22 | WRITE by key of a key that is in the file; WRITE or REWRITE of a record whose alternate key holds a value another record has |
| 23 | READ, REWRITE or DELETE by key of a key that is not in the file |
| 35 | OPEN INPUT, I-O or EXTEND of a file that is not there |
| 39 | OPEN of a file that is not an indexed file of these records (the reference interpreter's own) |
| 41, 42 | OPEN of an open file; CLOSE of one that is not |
| 43 | REWRITE or DELETE of the record last read, when the statement before was not a READ that found one |
| 46 | READ of the next record after the end was met |
| 47, 48, 49 | READ, WRITE, REWRITE or DELETE of a file not opened for it (WRITE of the next record needs OUTPUT or EXTEND; by key, OUTPUT or I-O) |

**What the checks make of it.** A READ by key reads the key out of the
record area, the RECORD KEY or the one KEY IS names: NEO5 reports a key
that has no value. The rest of the
record has a value only where the READ found one: under NOT INVALID KEY,
or where the status is known to be "00". Where no record was found, the
key the program put there is still there, and nothing else of the record
is counted on (GnuCOBOL leaves the record as it was; the Language
Reference does not say). INVALID KEY answers a record that is not there
and no other error, so it is not a look at the FILE STATUS: NEO6 reports
a status that is only ever answered that way.

**How the reference interpreter keeps the file.** As its records in the
order of their keys, one after the other, and nothing else. This is no
format a COBOL runtime reads: a file the interpreter wrote is not one
GnuCOBOL can open, nor the other way round, and the tests compare what
programs display and the statuses they get, not the files. The file
does not say which items are its keys: one that holds a value of an
alternate key twice is not taken for this file (status 39), and that is
all the interpreter can tell of a file made with other keys.

## Called programs

COBOL Neo reads one program at a time, and a CALL names a program it
does not have. So the checks do not follow a CALL; they take it to do
this, and no more:

- **An item passed BY REFERENCE has been given a value.** It may be
  unset before the CALL (that is how a result comes back), and it counts
  as set after it. If the called program in fact leaves it alone, a read
  of it afterwards is a read of unset storage that NEO5 does not report.
- **Nothing known of such an item is known afterwards**: not its value
  or its range (a subscript gets its check again), not that VALIDATE
  passed it (an UNTRUSTED record passed BY REFERENCE must be validated
  again), not which view of a REDEFINES is live.
- **An item passed BY CONTENT is read**, and is afterwards what it was.
- **Passing an UNTRUSTED record is not a use of it.** The called program
  may be the one that validates.
- **Nothing else is touched.** Storage that is not passed is as before.

In a called program, the LINKAGE SECTION is storage of the caller and
is taken to be set. A parameter that should not be trusted is marked
`UNTRUSTED` like any other record, and must then pass VALIDATE before it
is used. Whether the caller passes what the LINKAGE SECTION describes
(as many arguments, as long, of the same PICTURE) is not checked: it
would take both programs.

**Two programs are known by name**: `CEE3ABD` and `CEE3AB2`, the
services of IBM Language Environment that end the run with an abend. Of
each the z/OS Language Environment Programming Reference says "There is
no return from this service" (z/OS 3.1, read on 2026-12-05). So the
checks take the run to end at such a CALL, as at STOP RUN, and what the
service is given to be read; a program that answers an error this way
is not reported for what could only happen if the CALL came back. The
name must be a literal in capital letters. GnuCOBOL has no such service:
there the translation stops at the CALL with "module 'CEE3ABD' not
found", which ends the run too, and the CALL gets a note. With ON
EXCEPTION the two part (see the twelfth difference below), and the
checks follow the statements of ON EXCEPTION as well.

A name is the PROGRAM-ID letter for letter, as GnuCOBOL takes it. The
IBM compiler, under its default PGMNAME(COMPAT), folds names to upper
case, so `CALL "helper"` reaches HELPER there and nothing under
GnuCOBOL; a literal with small letters gets a note, `NEO-GNUCOBOL`.

**The reference interpreter** runs a CALL when it is given the called
programs (`cobneo run MAIN.cbl SUB.cbl ...`). A called program keeps its
storage and its open files from one CALL to the next, until CANCEL;
RETURN-CODE is one for the whole run (see above); STOP RUN in any
program ends the
run, and the end of a called program goes back. The arguments are
copied in, and those passed BY REFERENCE copied back, which is the same
as working on the caller's storage as long as no storage is passed
twice. Where COBOL does not define what happens, the interpreter stops
and says so: a different number of arguments than PROCEDURE DIVISION
USING names; a parameter longer than its argument; the same storage
passed twice BY REFERENCE; a program that calls itself, directly or
through another; a CALL of a program that was not given, with no ON
EXCEPTION. A CALL of CEE3ABD or CEE3AB2 ends the run and says so, with
the abend code; if a program of that name is given, that one is run
instead, and has to end the run itself. What a run is seen to do (the
monitor of the stress tests) is recorded for the first program only.

## The COBOL it writes

- Fixed format, statements one to a line, nesting shown by indentation,
  every IF, EVALUATE and conditional statement closed by its END-.
- The original names, level numbers and comments. Sentences end where
  they ended. A paragraph name that more than one section has is written
  with its section (`PERFORM STEP OF WORK`), wherever it is named; and a
  THRU that names a section is written THRU the last paragraph of that
  section, which is the same.
- No COPY, no library, and no CALL but those of the source: the text of
  a copybook is written out where its COPY stood, with what REPLACING
  changed; `VALIDATE` becomes IF ... IS NOT NUMERIC
  and range tests on an item named `NEO-VALID-FLAG`, added to
  WORKING-STORAGE; a subscript check becomes an IF with DISPLAY, MOVE 16
  TO RETURN-CODE and STOP RUN.
- Three things are not written as they stand, because GnuCOBOL 3.2 gets
  them wrong (see below): ADD or SUBTRACT (without GIVING) into a COMP-3
  item with `ROUNDED` and no MODE gets `MODE IS NEAREST-AWAY-FROM-ZERO`,
  which is what ROUNDED means, written out; the same statement with
  `ROUNDED MODE IS NEAREST-EVEN` is written with GIVING
  (`ADD a TO p` as `ADD a TO p GIVING p`), which says the same; and a
  zoned item compared with a negative literal of more integer digits
  than the item has is compared instead with the lowest value its
  digits allow, which says the same (`U < -250` for a two-digit item
  becomes `U < -99`). So in these three places the translation of an
  old program does what COBOL says, where the original compiled by
  GnuCOBOL 3.2 does not. This is never done silently: each such place
  gets a note, `NEO-GNUCOBOL`, at its line. With
  `--keep-gnucobol-behaviour` all three are written as they
  stand (and the note says what GnuCOBOL will then do), for a
  translation that does under GnuCOBOL 3.2 exactly what the original
  does.
- A statement that can take ON ..., AT END or INVALID KEY phrases and
  has none is written without its END- word, but for one place: as the
  last statement before a NOT phrase of the statement around it, it is
  closed (`ADD 1 TO B END-ADD` before `NOT ON SIZE ERROR`), as the
  source must have closed it. Left open there, it takes the NOT phrase
  for its own. A STRING is always closed.
  **Version 1.0.0 did not close it**: of
  `ADD 5 TO A ON SIZE ERROR ADD 1 TO B END-ADD NOT ON SIZE ERROR
  DISPLAY "..." END-ADD` it wrote the inner ADD without END-ADD, and
  the NOT ON SIZE ERROR became the inner ADD's. The translation then
  displayed the line when the outer ADD overflowed and the inner one
  did not, and did not display it when the outer ADD went well: the
  wrong way round both times. So with COMPUTE, SUBTRACT, MULTIPLY,
  DIVIDE and READ. Found on 2026-12-06 and measured on the 1.0.0 that
  was released; a translation made with 1.0.0 of a program that closes
  a statement just before a NOT phrase is wrong there, and should be
  made again. Version 1.0.1 is 1.0.0 with this put right. A
  differential test now holds each kind of statement to this
  ([tests/programs/nested.cbl](tests/programs/nested.cbl)).
- GnuCOBOL's DISPLAY and ACCEPT have exception phrases of their own,
  and the IBM compiler's have none; so `ON EXCEPTION DISPLAY "..." NOT
  ON EXCEPTION ...` is read by GnuCOBOL with the NOT ON EXCEPTION
  belonging to the DISPLAY (see the seventh difference below). COBOL
  Neo reads it as IBM does and closes such a DISPLAY with END-DISPLAY,
  so that GnuCOBOL reads the same.
- Numeric-edited items are written as they stand. Five shapes of their
  PICTURE come out otherwise under GnuCOBOL 3.2 than the Language
  Reference has them (the fourteenth to the eighteenth differences
  below); a note, `NEO-GNUCOBOL`, stands at each such item. And where a
  MOVE into such an item drops digits because TRUNCATED says so, a note
  stands at the MOVE (the nineteenth).
- Binary items are written as they stand. GnuCOBOL with `-std=default`
  gives a binary item of one or two digits one byte, where IBM (and
  COBOL Neo's interpreter) gives two: a translation that has such an
  item must be compiled with `-fbinary-size=2-4-8` (or `-std=ibm`), or
  its records and groups come out shorter. COBOL Neo says so in a note,
  `NEO-GNUCOBOL`, at the first such item, and in a comment at the top of
  the COBOL it writes. Items of three digits and more are the same size
  either way.
- What COBOL Neo writes, it reads: a translation given back to it as a
  source is read, and runs in the reference interpreter as the program
  it was written from. The tests ask this of every translation they
  make (see "Read again" under the stress tests). One translation is
  left out, of a VALIDATE of a binary item: the test it becomes (is the
  value one the PICTURE has digits for?) reads the item as it is, which
  in the interpreter only a generated statement may. Read again it is a
  statement like any other, and where the item holds more than its
  PICTURE the interpreter stops there, as it does for any such read.
- A source map (JSON) beside it: for each line written, the line of the
  source it came from and whether it was carried over (`source`),
  generated for a Neo construct on that line (`generated`), a comment
  (`comment`), or a header COBOL Neo writes (`structure`, line 0). A
  line that came from a copybook has a `file` as well, the copybook, and
  its line is the line there. The words that continue or close a
  statement (ELSE, ON SIZE ERROR, END-IF) point at the line where the
  statement begins.

## Cryptography: an inventory

`cobneo cbom` lists the ICSF callable services a source names: in
`CALL 'CSNBSAE'`, and in other literals (how a dynamic CALL gets its
target). It writes a CycloneDX 1.6 cryptography bill of materials: a
`cryptographic-asset` for each service, with the file and line of each
occurrence. It reads tokens only, so it works on programs the translator
refuses. It carries out COPY first, and
lists a name found in a copybook at the copybook and its line, once
however many sources copy it. A copybook that is not found is an error
here too: a list that leaves part of a program unread would look
complete and not be.

**The names.** The table of services ([src/cbom.rs](src/cbom.rs)) is
Appendix I, table 689 ("Resource names for CCA and ICSF entry points") of
IBM's *z/OS 3.1 Cryptographic Services ICSF Application Programmer's
Guide*, SC14-7508-60, for ICSF FMID HCR77E0, last updated 2025-06-13,
read on 2026-12-04: all 197 rows, each with its descriptive name and its
four entry point names (CCA and ICSF, 31-bit and 64-bit), taken from the
text of the PDF by a script. Four names that the headings of the book's
chapters give and the table does not are added from those headings.
Nothing in the table comes from anywhere else. Editions for other z/OS
releases have not been read.

**What each entry says.** The name found, the title the book gives the
service, and a CycloneDX primitive and function read off the words of
that title and nothing else: `hash`, `mac`, `signature`, `pke`,
`key-agree`, `kdf` where the title says so; `unknown` where it does not
(Encipher does not say which cipher); `other` for services that manage
keys or tokens. The algorithm, mode and key length a service runs are
chosen at run time by its rule array and are not resolved: this is an
inventory by name.

A name with the shape of a callable service (CSNB, CSNE, CSND, CSNF or
CSF and a short name) that is not in the table is listed as unclassified
rather than dropped. The five entry points of the book's Utilities
chapter that only convert or edit characters are left out.

**The format.** The output is validated against the CycloneDX 1.6 schema
by the CycloneDX project's own tool (`cyclonedx validate`, cyclonedx-cli
0.30.0), in the tests: a BOM with services of every kind in the table,
one with none, and one over two sources all pass, and a BOM with a
primitive the schema does not know is refused. The tool is used by the
tests only; `cobneo` depends on nothing.

COBOL Neo implements no cryptography; a CRYPTO statement and its
expansion to ICSF and PKCS #11 are planned for 1.2.

## Verification

Measured on 2026-12-06, Linux x86-64, rustc 1.99.1, `cobc (GnuCOBOL) 3.2.0`
with `-std=default -fbinary-size=2-4-8`, cyclonedx-cli 0.30.0.
`cargo test` runs 288 tests; all
pass.

Wherever a suite below runs a translation both in the reference
interpreter and under GnuCOBOL, the translation is also given back to
COBOL Neo as a source, and must run in the interpreter as the program
it was written from (but for the one translation named under "The
COBOL it writes").

| Suite | Tests | What it shows |
|---|---|---|
| `src` (unit) | 26 | decimal arithmetic against i128, rounding modes, the lexer, the numbering of lines through copybooks, the reserved words, the table of ICSF entry points; numeric editing: the 30 examples of the Language Reference, 17 pictures that are none, and the shapes GnuCOBOL writes otherwise told from those beside them |
| `tests/accept.rs` | 6 | FUNCTION CURRENT-DATE at three instants, moved whole and in part, three ways that agree, with the digits let go to a number and five things refused; ACCEPT: the date and the time at five instants (a leap day, the last second of a year, the first day of a century) and four inputs (lines cut and filled out, an empty one, none), each run three ways that agree, GnuCOBOL being given the same date and input; digits dropped, and reported; an UNTRUSTED record accepted into; six things refused |
| `tests/binary.rs` | 7 | binary items: every spelling and size written to a file and compared byte for byte with what GnuCOBOL writes; stores cut to the PICTURE, and reported; group moves; VALIDATE of a binary item; a value past the PICTURE stopping the interpreter; seven things refused; the note for GnuCOBOL |
| `tests/call.rs` | 12 | CALL and the LINKAGE SECTION: five sets of programs run three ways that agree (the translations in the reference interpreter and, in one executable, under GnuCOBOL; and the sources as they stand under GnuCOBOL), with BY REFERENCE and BY CONTENT, storage kept and cancelled, nested calls, STOP RUN and RETURN-CODE from a called program, RETURN-CODE read after a CALL, a called program with a file; what the checks take a CALL to do; 19 things refused; seven things COBOL does not define, stopping the interpreter |
| `tests/checks.rs` | 94 | each of the eight checks finds what it should and is quiet on sound code; the three levels; 35 unsupported constructs refused with their line; a tab that takes text past column 72 named, in the warning and in the error that follows from what was cut; for NEO6, seven statements that read a FILE STATUS and so have looked at it, and six that have not, each held against what the monitor of the interpreter sees in a run; a loop that fills a table only by statements sure to store; VALIDATE refused where it cannot name an item; NEXT SENTENCE reported, and followed to after the period, as a run goes; FUNCTION MOD's range, a second argument that can be zero, and six things that are no argument of it |
| `tests/copy.rs` | 13 | COPY and REPLACING: six programs with copybooks run three ways that agree (the translation in the reference interpreter and under GnuCOBOL, and the source as it stands under GnuCOBOL, which carries out the COPY itself); 12 REPLACING phrases against the text written out; findings, refusals, the source map and messages name the copybook and its line; 12 COPY statements that cannot be carried out, refused |
| `tests/differential.rs` | 20 | 19 written programs and the README example: the reference interpreter and the generated COBOL under GnuCOBOL display the same, leave the same files, exit the same; one of them has a statement closed just before a NOT phrase of the statement around it, for each of ten kinds of statement |
| `tests/generated.rs` | 7 | 104 generated programs, 3,600 arithmetic statements, compared the same way; and 24 more, each also shared out between a program and one it calls, which together must display what the one displays |
| `tests/edited.rs` | 5 | numeric-edited items: the 30 examples of the Language Reference moved and displayed in the reference interpreter, 28 of them also under GnuCOBOL; 18 lines of every way such an item is used, the same under GnuCOBOL; what the PICTURE has no place for reported, and dropped in a run only where it was; when such an item has a value; 23 things refused |
| `tests/gnucobol_differences.rs` | 20 | the nineteen differences listed below, as they stand, and that the first, the sixth (in a comparison, and in a range of EVALUATE, of a level-88 name, of VALIDATE), the seventh and the eighth do not reach a translated program |
| `tests/indexed.rs` | 9 | indexed files: one file read and written one after the other and by key, in every state it can be in, with the status each statement should leave (47 lines of statuses and records, the same under GnuCOBOL); the file as the interpreter keeps it, and what is not such a file refused with 39; what is written; a record there only when the READ found it; a file with an alternate key read by it, written, rewritten and deleted from, no value of the key there twice (29 lines, the same under GnuCOBOL); what a READ by an alternate key reads; a file with a value of the key twice refused with 39; 23 things refused |
| `tests/initialize.rs` | 4 | INITIALIZE: a record with FILLER, a redefinition, a table and three usages, against GnuCOBOL; what it sets counted as set and no more; a validated record no longer validated; five phrases refused |
| `tests/refmod.rs` | 7 | reference modification: read, stored into, compared, after subscripts and qualifiers, run three ways that agree; which characters have a value; characters of an UNTRUSTED record; with items for the start and the length, three ways, the checks generated and left out where a loop keeps its counter within the item; a start or a length outside the item stopping the run four ways with RETURN-CODE 16, reported where it is known and where no check can be put; what the checks take such characters to read and to set; 20 things refused |
| `tests/sections.rs` | 12 | sections: four programs run three ways that agree (as for COPY); names that two sections have, and the nine ways a name cannot be told apart, refused; what is written; NEO2 on a section and on a THRU; the checks following a performed section; EXIT PARAGRAPH and EXIT SECTION three ways, an EXIT SECTION that leaves a PERFORM, and the checks following an EXIT |
| `tests/string.rs` | 6 | STRING: 29 lines of every way it is written (delimiters, a POINTER, overflow, a STRING that just fills its receiver, one inside ON OVERFLOW of another), the same in the reference interpreter and under GnuCOBOL; NEO1 where the fields may not fit and nothing answers it, and a run dropping characters only where it was reported; what is read and which characters have a value afterwards; what was known of the receiver and the POINTER ended, a switch among it; 20 things refused |
| `tests/stress.rs` | 10 | fuzzing, soundness against a monitored run (arithmetic and tables, files, indexed files, VALIDATE and discriminators), every translation made there read again and run, programs cut into copybooks, programs put into sections, numeric-edited PICTUREs made at random, scale, and a run that goes ever deeper, at the weak strength (see below) |
| `tests/switches.rs` | 9 | switches: a program that turns the FILE STATUS into a result and the result into its end-of-file switch, written four ways, with nothing reported and run three ways that agree; an error left unanswered, a record used outside the test, a switch stored into, a file read again, each reported, and three of them seen to happen in a run; a switch of three values; ZERO and SPACE as values; VALUE counting only in a program that ends the run; CEE3ABD and CEE3AB2 |
| `tests/systems.rs` | 3 | three whole programs written in COBOL Neo (see below) |
| `tests/legacy.rs` | 3 | three older-style programs that trip the checks: translated at `warn`, refused at `strict`, and under GnuCOBOL the translation does what the original does |
| `tests/cli.rs` | 15 | the commands, exit statuses, the source map line by line, the CBOM and its validation against the CycloneDX 1.6 schema, the note and the option for rounding under GnuCOBOL, the first example above; copybooks found beside the source, with `-I` and in a library, a copybook not found stopping every command, and the CBOM reading copybooks; `run` with the programs that are called, with the standard input and with `--now` |

The **reference interpreter** ([src/interp.rs](src/interp.rs)) runs the
lowered program with exact decimal arithmetic and keeps storage as bytes:
zoned decimal with the sign in the zone of the last digit, packed decimal
with the sign in the last half-byte, as GnuCOBOL lays them out on an ASCII
machine, and binary with the high-order byte first. The generated
programs take 12 items of 1 to 18 digits, zoned, packed and binary (a
third each), signed and unsigned, with values at the edges (zero, the
largest, one unit, a half), and run MOVE, COMPUTE and every form of the
four arithmetic statements over them, with each rounding mode and with
and without ON SIZE ERROR; every result is displayed and, at the end, the
bytes of all items. With `COBNEO_GEN_SCALE=15`, 1,560 such programs
(54,000 statements) were run and agreed, binary items among them, and
so did 360 more shared out over a CALL; that run is what found the
eighth difference below.

Without GnuCOBOL on the path, or without `cyclonedx` for the one test
that validates the CBOM, the tests that need them fail; they do not skip.
Both are in `shell.nix`.

The same checks are tied to the parts of the code in
[steward.ledger](steward.ledger) and run with `steward verify`, which
records them in `steward.history`.

### Stress tests

`tests/stress.rs` runs at three strengths (`COBNEO_STRESS=weak`, the
default; `medium`; `strong`). All three were run on 2026-12-06 and pass.

| | weak | medium | strong |
|---|---|---|---|
| Sources damaged at random (lines dropped, swapped, words and characters changed, COPY statements put in) | 3,000 | 40,000 | 400,000 |
| Generated programs with loops, tables, branches and paragraphs, sentences and NEXT SENTENCE, EXIT PARAGRAPH, INITIALIZE, STRING, FUNCTION MOD and reference modification (by numbers and by items), over zoned, packed, binary and numeric-edited items, run with the monitor | 150 | 2,000 | 20,000 |
| Of those, also compiled and run by GnuCOBOL | 12 | 80 | 400 |
| Generated programs that write a file and read it back, run with the monitor | 75 | 1,000 | 10,000 |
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
  missing, or copy themselves. At strong: 44,880 translated, 355,120
  refused, 0 panics.
- **Soundness.** The reference interpreter records what a run does:
  stores that drop digits, reads of storage never set, FILE STATUS left
  unread. For each generated program, every such event must have been
  reported by NEO1 or NEO5 on that line; no subscript may leave its table,
  and no reference modification its item, without a generated check
  stopping the run; and GnuCOBOL must display what the interpreter
  displays. A STRING that drops characters with no ON OVERFLOW counts
  as a lossy store. At strong, 23,868 lossy stores and 74,428 reads of
  unset storage were seen in 20,000 programs, and every one had been
  reported; 10,184 runs were stopped by a generated check, none ran
  outside a table or an item. Of the 20,000, 8,143 have a NEXT
  SENTENCE, 12,490 a FUNCTION MOD, and 5,494 move a number into a
  numeric-edited item. This shows the checks did not miss what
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
  7,679 such reads and 27,400 statuses left unread were seen in 10,000
  programs, and every one had been reported; 3,971 statuses were handed
  on or shown and none of those was reported; of the 1,621 programs
  that go by a switch set from a result, 509 had nothing for NEO5 to
  report. Four changes that make NEO6 wrong were tried (any read taken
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
  with alternate keys found the thirteenth difference from GnuCOBOL
  below. A READ by an alternate key made to read the RECORD KEY instead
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
  `8 of CUT3` cut.) At strong, 20,000 programs were cut into 78,082
  copybooks, 28,839 of them copied with REPLACING and 15,962 from inside
  a copybook; 19,831 were translated alike, with 367,819 findings, and
  169 refused alike. This shows that COPY changes nothing where the text
  is the same. It says nothing of text that REPLACING makes differ in
  more than one word, which the 12 phrases of `tests/copy.rs` cover.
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
  strong, 20,000 programs were put into 38,173 sections and 15,515
  PERFORM and GO TO statements turned; 19,413 came out alike, with
  365,146 findings, 198 were refused alike, and 400 agreed with
  GnuCOBOL. (The other 389 were left as they are: they have sections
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
  programs and of 44,622 damaged sources were read again, and none did
  anything else than its source. With the error of 1.0.0 put back (a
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
  numbers that fit; of those that do not, see the nineteenth
  difference below.
- **Scale.** The long program is checked and translated in about 12
  seconds at strong (153,462 lines), and run in about 2, when this test
  runs alone.

What these tests found, all since put right: a paragraph that performs
itself was not reported, and brought the interpreter down; a store that
does not happen (ON SIZE ERROR, a zero divisor) was taken to have given a
value; a divisor that can be zero, and a loop counter too small for its
loop, were not reported; a subscript known to be always outside its table
got a finding but no check; a loop with nothing in it never reached the
interpreter's limit; nesting had no limit; the sixth difference from
GnuCOBOL below; a FILE STATUS left unread inside a loop was hidden by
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
(the sixteenth to the nineteenth below), and one that it lists too
narrowly (the fourteenth). Of the first 3,000 PICTUREs GnuCOBOL wrote
881 otherwise than the reference interpreter for some number. Each
kind was held against the Language Reference, and in each the
interpreter writes what it says; so nothing was changed in what COBOL
Neo writes or runs, and the notes, this list and the tests were.

What they did not find: the statement left open before a NOT phrase
(see "The COBOL it writes"), which was in 1.0.0 and made a translation
do what its source does not. The generators wrote no statement closed
by its END- word inside ON SIZE ERROR with a NOT phrase after it, so no
generated program had the shape, and of the generated programs only
some are run under GnuCOBOL. It was found by reading what is written
for STRING. A written program now holds it, the generators write the
shape, and every translation is read again (above).

### Real programs

The programs of AWS CardDemo
(github.com/aws-samples/aws-mainframe-modernization-carddemo, at commit
59cc6c2 of 2025-10-16, Apache-2.0), a credit card application written
for the mainframe, were given to `cobneo` as they are, with their
copybooks. It has 44 programs, 30,175 lines. This is a count, not a
test in this repository: the programs are not copied here.

- 25 use EXEC CICS, and stop at the first COPY of a copybook that CICS
  supplies and CardDemo does not (DFHAID, DFHBMSCA) or at the EXEC.
- Of the 19 batch programs, **9 are read, checked and translated**, and
  GnuCOBOL accepts the translation (`cobc -fsyntax-only`, no message):
  CBACT02C, CBACT03C, CBACT04C, CBCUS01C, CBSTM03B, CBTRN01C, CBTRN02C,
  CBTRN03C and COBSWAIT, 3,331 lines. They were not run: their files
  are VSAM data sets, which neither GnuCOBOL nor the reference
  interpreter reads.
- The other 10 stop at: USAGE COMP-5 (3; they are IMS programs, and
  the ENTRY statement and the calls of DL/I come next), a RECORD KEY
  that is not an item of the record of its file but of WORKING-STORAGE
  (2; the Language Reference has that the key "must be described within
  a record description entry associated with the file", so these are
  refused, not unread), EXEC DLI and EXEC SQL (2), and one each at a
  hexadecimal literal, RECORDING MODE V, and a copybook whose lines
  begin with tab characters, which take its text past column 72
  (GnuCOBOL refuses it as well).
  Each is the first thing that stops the program, not all that would.
  Behind RECORDING MODE V (CBACT01C) there are records of
  varying length (RECORD IS VARYING ... DEPENDING ON) and a CALL of an
  assembler routine. Behind the hexadecimal literal (CSUTLDTC) there
  are level-88 names on a group, with such literals for values, OCCURS
  DEPENDING ON and LENGTH OF, in a program that is there to call
  CEEDAYS, a service of IBM Language Environment.

Four of the nine were added by reading one to three things each:
FUNCTION CURRENT-DATE in a MOVE (CBTRN02C), reference modification with
an item for the length (CBSTM03B), ALTERNATE RECORD KEY with STRING
(CBACT04C), and numeric-edited items with NEXT SENTENCE and FUNCTION
MOD (CBTRN03C). An earlier count here gave "a RECORD KEY that is
binary" and
"a data description COBOL Neo does not read" for what are the key
outside the record and the tab characters; that came of reading the
message and not the program.

On the first five, the checks report 15 things, and note four CALLs of
CEE3ABD. Some are what the checks are for: a READ by key whose FILE
STATUS is never looked at, only INVALID KEY (NEO6, two READs);
characters accepted from the input moved to a number unchecked (NEO8); a
binary item of four digits moved to one of three (NEO1, in four
programs). Four are NEO5, all in CBTRN01C, and each is a way the program
can go. Its loop reads the daily file and, once the READ has met the
end, goes on to use the record outside the test of its end-of-file
switch (three places): the last record a second time, and with an empty
file a record that was never read. And a READ by key that fails other
than by "no such key" leaves the program's own switch at zero, so that
the account number is taken from a record that was not read (one place;
the NEO6 on that READ says why).

Four of the five keep "was a record read" in a switch set from a
switch (the FILE STATUS makes a result, the result sets the end-of-file
switch), and answer an error with a CALL of CEE3ABD. Before NEO5
followed both, it reported four places more, where the record had in
fact been read; those are gone. (This section used to call all eight
NEO5 reports wrong. Four were.)

On the four that were added the checks report 111 more, which have not
all been gone through one by one. One of them is read off the source:
in CBTRN03C, which prints the report of transactions, the loop that
reads the file has `IF` the date is in the range asked for `CONTINUE
ELSE NEXT SENTENCE END-IF`, and the next period is the one after
`END-PERFORM`. By the rule of the Language Reference the first
transaction outside the range ends the loop, and the report with it,
before the totals; NEO2 reports the NEXT SENTENCE and says that it
leaves the PERFORM. (CBTRN03C has 37 in all. NEO1, 16: 14 are sums
that can overflow, and one is the second argument of FUNCTION MOD, the
size of a page, an item whose VALUE the checks do not go by in a
program that ends with GOBACK. NEO5, 7: fields of records used where
their READ is not known to have found one. NEO6, 9: on three READs by
key answered by INVALID KEY alone. NEO8, 4.) CBTRN02C (32) is written
as CBTRN01C
is: two READs by key and a REWRITE answered by INVALID KEY alone, their
status never looked at (NEO6, 11), and what those READs should have
read used further on, besides two records written to their files with
a FILLER that nothing set (NEO5, 11). CBSTM03B (22) is a program that
opens, reads and closes four files for its caller: it goes by PERFORM
... THRU and GO TO (NEO2, 17). It hands each FILE STATUS back to its
caller by a MOVE without testing it, and NEO6 used to report those
twelve statements; a statement that reads the status has looked at it
now, as the monitor of the interpreter always had it, and they are
gone. CBACT04C (20) adds up interest in items that can overflow with no
ON SIZE ERROR (NEO1, 7) and reads items of records before the READ
that fills them is known to have found one (NEO5, 10); one of those is
the record it writes, which has a FILLER that nothing set and a
description of 100 characters into which a STRING moves 24. Its two
STRING statements fit their receivers, and NEO1 says nothing of them.

Before these programs were looked at, none was read: what they needed
beyond COPY, sections, binary items and CALL was found by counting what
stopped them, and indexed files, ACCEPT, INITIALIZE, reference
modification and a FILE STATUS in a group were added for it.

### Three systems

Under [systems/](systems/) are three whole programs written in COBOL Neo,
each with its input data and the output it must produce. All three pass
`strict` with no finding, and for each the reference interpreter, the
translation under GnuCOBOL, and the expected output agree, file for file
and byte for byte. Run with the monitor, none of the three drops a digit,
reads storage before it is set, or leaves a FILE STATUS unread.

| | Lines | What it does | Data |
|---|---|---|---|
| `interest` (small) | 213 | interest, tax and net pay for each account; rejects | 40 balances, 7 turned away |
| `ledger` (middle) | 538 | loads a master of packed-decimal records into a table, applies deposits, withdrawals and transfers with fees and limits, writes the new master and a journal, proves the books | 60 accounts, 400 transactions |
| `clearing` (the middle of a larger system) | 767 | stands between banks and settlement: validates payments and returns, applies fee tiers and debit caps, holds and retries first-priority payments, nets positions, proves them three ways before handing on | 14 banks, 430 instructions, all 11 outcomes reached |

The expected output is not made by running the COBOL.
[systems/tools/model.py](systems/tools/model.py) states the rules of each
system a second time, in Python with decimal arithmetic, and writes the
input and the expected output from there. The same author wrote both, so
this guards against a slip in one of them, not against a rule understood
wrongly in both.

Writing them found, in COBOL Neo itself: no way to set the exit status
(now `MOVE n TO RETURN-CODE`); a `RANGE` on an item with a fraction was
not used to judge overflow, and neither was `IS NEGATIVE`; one name could
be a paragraph and a data item at once, which GnuCOBOL then refused. And
in the programs, before they ran once: a status item displayed before any
file had set it, a constant moved to an item one digit too short for it,
a difference stored unsigned, and an unvalidated record moved to a reject
line.

### Where GnuCOBOL 3.2 and the reference interpreter differ

The differential tests found these; `tests/gnucobol_differences.rs` shows
each one. The first and the sixth do not reach a translated program
unless asked to: COBOL Neo writes them so that GnuCOBOL does what COBOL
says, notes each place, and the generated tests cover them; the same
holds for the eighth. Nor does
the seventh, which is not a fault of GnuCOBOL's but a statement it reads
otherwise than the IBM compiler. The other four are translated as
they are written, and the generated
tests keep away from the second and third. The first is known to
GnuCOBOL's maintainers (their
bug #934, "BCD ADD/SUBTRACT does not apply default ROUNDED mode") and is
put right in the development branch (r5289, July 2024), but not in 3.2,
which is still the newest release. The fourth and the sixth were
reported on 2026-12-05 as GnuCOBOL bugs
[#1311](https://sourceforge.net/p/gnucobol/bugs/1311/) and
[#1310](https://sourceforge.net/p/gnucobol/bugs/1310/); the reports as
filed, and the programs that show them, are under
[gnucobol-reports/](gnucobol-reports/). Both go away with
`-fno-constant-folding`. The code that causes them
(`cb_build_binary_op` and `compare_field_literal` in cobc/tree.c) reads
the same in the 3.2 release, the 3.x branch and trunk as of 2026-12-05;
this is from reading the source, not from building the development
branch. Neither has been answered yet.

1. ADD or SUBTRACT of one operand (or of literals only) into a COMP-3
   item with `ROUNDED` and no `MODE`: GnuCOBOL cuts the fraction off
   instead of rounding. With a zoned receiver, a MODE, GIVING, or COMPUTE,
   it rounds.
2. A COMP-3 item of an even number of digits: after MOVE, or ADD or
   SUBTRACT of one operand, GnuCOBOL can leave one digit too many in its
   bytes. The value read back is the same; the bytes are not.
3. `ROUNDED MODE IS PROHIBITED`: GnuCOBOL leaves the item unchanged
   whenever the expression has more fraction digits than the item, even
   when they are all zero. The interpreter stores a result that fits
   exactly.
4. A product with the literal 0 is worked out by GnuCOBOL when it
   compiles, so a division by zero in the other factor raises no size
   error.
5. A negative value whose digits are all dropped is stored by GnuCOBOL as
   zero with a negative sign; the interpreter stores zero positive. The
   two compare and display alike. The tests store every zero afresh before
   they compare bytes.

6. A zoned (DISPLAY) item compared by <, <=, > or >= with a negative
   literal that has more integer digits than the item: GnuCOBOL answers
   the wrong way round (for a `PIC 9(2)` item holding 6, `< -250` is
   true to it). Equality, packed items, and literals the item's digits
   could hold are compared rightly. The same comparison is made, unseen,
   by a THRU range: `WHEN -250 THRU -1` of an EVALUATE and
   `VALUE -250 THRU -1` of a level-88 name go wrong the same way, and so
   would the `RANGE` that VALIDATE tests. COBOL Neo writes such an
   EVALUATE as EVALUATE TRUE over the comparisons, and such a name as the
   comparisons it stands for, and puts those right.

7. `CALL ... ON EXCEPTION DISPLAY "A" NOT ON EXCEPTION DISPLAY "B"`:
   GnuCOBOL's DISPLAY can have ON EXCEPTION and NOT ON EXCEPTION of its
   own (for a screen), so GnuCOBOL gives the NOT ON EXCEPTION to the
   DISPLAY, and runs it when the DISPLAY went well, that is, when the
   CALL did not. The IBM compiler's DISPLAY has no such phrases, and
   there the NOT ON EXCEPTION is the CALL's. This is GnuCOBOL's
   extension at work, not a bug, and was not reported. A source compiled
   by GnuCOBOL as it stands does one thing, and its translation the
   other: the translation does what the IBM compiler's reading says.

8. ADD or SUBTRACT of one operand (or of literals only) into a COMP-3
   item with `ROUNDED MODE IS NEAREST-EVEN`: GnuCOBOL rounds an exact
   half away from zero (0.25 becomes 0.3, 0.45 becomes 0.5) instead of
   to the even digit. A zoned or binary receiver, a second operand that
   is an item, GIVING and COMPUTE are rounded rightly, and so are the
   other modes. These are the statements of the first difference, and
   this may be the same fault in another place. COBOL Neo writes such a
   statement with GIVING (`SUBTRACT a FROM p GIVING p ...`), which says
   the same and is rounded as asked, and notes it; a statement with more
   than one receiver cannot be written so, and is left and noted. It was
   found on 2026-12-05 by the generated tests at fifteen times their
   usual number, and reported the same day as GnuCOBOL bug
   [#1312](https://sourceforge.net/p/gnucobol/bugs/1312/); the report is
   under [gnucobol-reports/](gnucobol-reports/). The cause is in
   `cob_add_bcd` in libcob/numeric.c: the list of rounding modes that
   need to know whether the dropped digits are exactly a half leaves
   NEAREST-EVEN out. That code reads the same in the 3.2 release, the
   3.x branch and trunk (r5794), so the change made for #934 does not
   cover it; this too is from reading the source, not from building the
   development branch. On 2026-12-06 it is open, with two comments by
   others; neither says whether the code will be changed.

9. REWRITE by key (ACCESS MODE RANDOM) of a key that is not in the
   file: the Language Reference has status 23, a record that does not
   exist; GnuCOBOL gives 21. Neither changes the file.
10. REWRITE of the record last read (ACCESS MODE SEQUENTIAL) with its
    key changed since the READ: the Language Reference has status 21 and
    the file as it was; GnuCOBOL gives 00 and puts the record under the
    new key.
11. OPEN EXTEND of an indexed file, then WRITE of a key below the
    highest in the file. The Language Reference puts the file after the
    record with the highest key and has WRITE add records "as if the
    file were opened OUTPUT", in ascending order; that a lower key is
    then a sequence error (21) is what the interpreter makes of this,
    not a sentence of the Reference. GnuCOBOL writes the record where
    its key puts it.

12. `CALL 'CEE3ABD'` or `CALL 'CEE3AB2'` (see "Called programs"). Under
    IBM Language Environment the run ends there with an abend, and so
    it does in the interpreter. GnuCOBOL has no such service: it stops
    with "module 'CEE3ABD' not found", which ends the run as well, but
    where the CALL has ON EXCEPTION it runs those statements and goes
    on. This is no fault of GnuCOBOL's: the service is IBM's.
13. WRITE of the next record (ACCESS MODE SEQUENTIAL) into an indexed
    file opened OUTPUT, of a record whose alternate key, without
    DUPLICATES, holds a value a record of the file has already. The
    Language Reference has status 22 for a record "that would create
    ... a duplicate alternate record key"; GnuCOBOL gives 21, the status
    of a key out of order. Neither writes the record, and INVALID KEY
    answers both. In a file opened EXTEND, and writing by key, GnuCOBOL
    gives 22 as well. Found on 2026-12-06 by the generated programs,
    the day alternate keys were first read.
14. A numeric-edited PICTURE that begins with + or - and has the
    currency symbol after it, next (`-$999.99`, `+$$$9.99`) or further
    on (`-/$$9`). The sign is an
    editing sign control symbol: a - stands for a space or -, a + for +
    or -, by the sign of the number. The Language Reference has
    `-$999.99` write +123.456 as ` $123.45`, and so does the
    interpreter. GnuCOBOL writes the sign as it stands in the PICTURE,
    whatever the number: `-$123.45`. With the sign last, with CR or DB,
    or with no currency symbol after the sign, it writes it rightly.
    Found on 2026-12-06 by the examples of the Language Reference, the
    day edited items were first read: 28 of its 30 examples come out
    the same under GnuCOBOL, and the two of this PICTURE do not.
15. A comma before the first digit position of an edited PICTURE
    (`-,999`). A comma is "the position within the item where the
    equivalent character is to be inserted"; GnuCOBOL writes a space
    there.
16. A 0 or a / inside the string of Z, * or floating characters of an
    edited PICTURE, or just after it (`ZZ/ZZ/ZZ`, `ZZ0ZZ9`, `--/--9`).
    The Language Reference has "any simple insertion symbols (B 0 / ,)
    within or to the immediate right of the string" be "part of the
    string": while the number has not begun they are not written, and
    123 comes out of `ZZ/ZZ/ZZ` as `    1/23`. GnuCOBOL leaves a comma
    or a B out there, and writes the 0 and the / always: `  / 1/23`.
    After a 9 or the decimal point (`Z9/99/99`), or with no digit
    position after them (`ZZZ0`), both write the same.
17. A floating currency symbol with no 9 after it and a + or - last
    (`$$$+`, `$$$,$$$-`). GnuCOBOL has a currency symbol that stands
    last, which the Language Reference has not, and takes the last $
    before the sign for it: -23 comes out of `$$$+` as ` $$3`, where
    it is `$23-`. Where the string goes on after the decimal point and
    a sign, CR or DB is last (`$$$.$$+`), GnuCOBOL refuses the PICTURE,
    and the translation does not compile. With a 9 before the sign, or
    with CR or DB and no point in the string, it writes the item
    rightly. (It also refuses some strings of two $ with a comma, B, 0
    or / between them and no 9, `$,$` and `$B$CR` among them; for
    those there is no note, and the compiler says so.)
18. A comma or a B after the decimal point of an edited PICTURE whose
    digit positions are all Z, * or floating characters (`ZZ.BZ`,
    `--.-,-`). Of such an item that is not zero, suppression stops at
    the decimal point, and what follows the point is written as it
    stands: 0.4 comes out of `ZZ.BZ` as `  . 4`. GnuCOBOL writes a 0
    for the comma or the B while the digits before it are zeros:
    `  .04`, which reads as another number. Where 9s follow the point
    (`ZZ.9B9`) both write the same.
19. A MOVE into an edited item that has no place for all of the
    number. The digits it has no place for are dropped, on the left
    and on the right, and what is left is edited: 90521 is 0521 in
    `-Z999` and is written `  521`, and 0.5 is zero in `ZZZZ+`, written
    as spaces. GnuCOBOL edits some such items by the digits it dropped.
    Measured: `-Z999` given 90521 shows ` 0521`; `++++.99` given
    7004.26, `+004.26`; `ZZZZ+` given 0.5, `    +`; `999-` given -0.5,
    `000-`. Others it writes the same: `ZZZ9`, `ZZ,ZZ9`, `$$$9`, `***9`
    and `---9` given a number too large. NEO1 reports every such MOVE.
    Where the MOVE has TRUNCATED, and NEO1 so has nothing to report, a
    note stands at the MOVE.

The last eleven are translated as they are written, so there a
translation under GnuCOBOL does what GnuCOBOL does, and the generated
tests keep away from the ninth to the eleventh and from the thirteenth
on. For the fourteenth to the eighteenth a note, `NEO-GNUCOBOL`, stands
at each item of such a PICTURE. None of the eleven has been reported.

The sixteenth to the nineteenth were found on 2026-12-06, after 1.1.0
was out, by making PICTUREs at random and moving numbers into them
under both (see "Stress tests"). Version 1.1.0 has no note for them,
nor for a sign with something between it and the currency symbol
(`-/$$9`), and its README names two shapes where there are five: a
translation made with 1.1.0 of a program with such a PICTURE says
nothing of it, and under GnuCOBOL 3.2 shows something else than the
reference interpreter does. The COBOL that 1.1.0 writes for it is the
same.

Two things in the interpreter follow GnuCOBOL rather than any standard,
and are part of what was compared: a quotient carries 38 more digits and
is then cut off (so `1 / 3 * 3` is 0.999...), and a MOVE between packed
items carries a sign of F from an unsigned source into a signed receiver.

### What has not been measured

- IBM Enterprise COBOL, and the Fujitsu and Hitachi compilers: neither the
  input they accept nor how the generated COBOL behaves under them.
- EBCDIC. Collating order, and the zone a sign is kept in, are those of an
  ASCII machine.
- Programs written by hand that are larger than the tests: the longest
  is the clearing system, 767 lines. The 153,462 lines of the stress
  tests are generated, the same few statements over and over, and show
  that size alone does not stop COBOL Neo, not how a real program of
  that size fares. Speed has been measured on that program only.
- GnuCOBOL versions other than 3.2.0, and `-std` settings other than
  `default`.
- What the checks take a CALL to do (see "Called programs") against
  what called programs do. The generated tests show that the
  interpreter and GnuCOBOL agree on a CALL; no generated test runs a
  caller with the monitor against a called program that, say, leaves
  its result unset. The assumption is stated, not measured.
- Dynamic calls as z/OS makes them (load modules, PGMNAME, a called
  program in another language). Under GnuCOBOL the tests link every
  program into one executable.
- ACCEPT on z/OS: the system input as records, and what a program
  finds at its end. The clock of the reference interpreter is UTC (the
  Rust standard library does not know the time zone); GnuCOBOL's is
  local time. With a date given to both, they agree.
- Binary items on a machine that keeps the low-order byte first: the
  bytes are those GnuCOBOL writes with its default `binary-byteorder`,
  big-endian, which is also IBM's. And binary items in the UNTRUSTED
  record of the generated programs for NEO3: those records are loaded
  from literals, which cannot hold every byte, so VALIDATE of a binary
  item is shown by one written test, not by the generator.
- COPY as the IBM compiler carries it out. The rules were taken from its
  Language Reference; what was compared is GnuCOBOL's own COPY, on the
  programs of `tests/copy.rs`. Copybooks in a z/OS library, and names
  told apart by their first eight characters only, have not been tried.
- The interpreter does not define MOVE of data that is not numeric into a
  numeric item, nor a subscript out of range with no generated check: it
  stops and says so.

## Plans

- **Proof.** Z3, not Lean, and as a tool of the tests only (like
  GnuCOBOL and cyclonedx-cli; `cobneo` stays without dependencies). What
  is to be proved is of one kind: for a given program, that where NEO1 is
  silent no value of the operands loses a digit, and where NEO7 generates
  no check no value leaves the table. Those are statements about bounded
  integers that a solver decides by itself, program by program, and a
  counter-example it finds is a test case. The stress tests show this for
  the runs they make; Z3 would show it for every value. Lean is for a
  theorem about all programs (that the analysis is sound), which needs
  the semantics written out in it first; that is not started, and is not
  planned before the language stops moving.
- **1.2.** First, what a look at real programs shows is still missing:
  the other intrinsic functions, variable-length records, OCCURS
  DEPENDING ON, hexadecimal literals, de-editing and arithmetic into
  edited items, ACCESS MODE DYNAMIC with START. Then what was planned
  for 1.1 and not done there, since 1.1 went to reading more of
  existing COBOL: procedures with typed arguments and local variables;
  typed module imports in place of COPY; free-format source; a date
  type; a CRYPTO statement switched by policy, with a key-handle type,
  expanding to ICSF and PKCS #11; a unit-test facility.
- **1.3.** A string type that carries its length and character encoding;
  typing of EXEC SQL and EXEC CICS.
- **After that.** Verification of the output for IBM Enterprise COBOL;
  reading the Fujitsu and Hitachi dialects.

## License

COBOL Neo is available under the GNU Affero General Public License,
version 3 only, with an exception that leaves the files `cobneo` generates
under terms of your choice, or under a commercial license from Shogo Toda
(Ackermann Computing). See [LICENSE](LICENSE), [NOTICE](NOTICE),
[COMMERCIAL.md](COMMERCIAL.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

Copyright 2026 Shogo Toda (Ackermann Computing).
