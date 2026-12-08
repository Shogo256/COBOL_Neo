<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# The COBOL it reads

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
  under it. A copybook that copies itself is refused. See
  [Copybooks](copybooks.md) for where they are looked for and how
  their lines are named.
- **Data.** Levels 01 to 49 and 77, and 88 (condition names, with THRU,
  on an elementary item or on a group, whose values are then
  alphanumeric literals or figurative constants).
  PIC 9, S, V and X, up to 18 digits, and the PICTURE of a
  numeric-edited item (see below). USAGE DISPLAY, COMP-3
  (PACKED-DECIMAL) and BINARY (COMP, COMP-4), also on a group. VALUE.
  OCCURS n TIMES, nested, and OCCURS DEPENDING ON (see below).
  REDEFINES. Qualification with OF and IN.
- **Alphanumeric literals** of 1 to 160 bytes: "The maximum length of
  an alphanumeric literal is 160 bytes. The minimum length is 1 byte"
  (Language Reference, "Basic alphanumeric literals"). A longer one,
  continued over lines or not, is refused with the line it begins on,
  as the IBM compiler refuses it; GnuCOBOL 3.2 takes one of 300
  without a word (measured on 2026-12-08). Refused since 1.2.0; 1.1.1
  takes it.
- **Literals in hexadecimal notation**, `X"C1C2"` and `X'C1C2'`, the
  X and the digits in either case: an alphanumeric literal of the
  bytes written, two digits to each. It is read wherever an
  alphanumeric literal is: in VALUE (of a level-88 name too, and with
  THRU), MOVE, a comparison, WHEN, a sending field and a delimiter of
  STRING, DISPLAY, WRITE ... FROM, an argument BY CONTENT, after ALL,
  and in COPY ... REPLACING. It is continued over a line as any
  literal is. The Language Reference has that "an even number of
  hexadecimal digits must be specified" and that "the maximum length
  of a hexadecimal literal is 320 hexadecimal digits": an odd number,
  more than 320, none at all, and a character that is no hexadecimal
  digit are refused, with the line the literal begins on. To the
  checks it is the characters it stands for: `X"3030"` is "00" where a
  FILE STATUS is tested, and a MOVE of one to a numeric item is a
  NEO8. Its bytes are what is written, on any machine; the characters
  they are depend on the machine (see
  [The COBOL it writes](writing.md)). Not read: such a literal as the
  name of a program (PROGRAM-ID, CALL, CANCEL) or of a file (ASSIGN).
- **OCCURS DEPENDING ON**, `OCCURS least TO most TIMES DEPENDING ON
  object` (without `least TO`, the least is 1): a table of as many
  occurrences as the object holds when a statement refers to it.
  Storage is laid out for the most. Such a table is read where it is
  the last item of its record, in WORKING-STORAGE or in the LINKAGE
  SECTION, so that no item has a place that varies. The object is an
  integer item, in no table and not in this one: in the same record
  before the table, or in another.
  A group that holds the table (each group above it, up to the record)
  is as long as the object makes it: what stands before the table, and
  that many occurrences. So it is sent by a MOVE, compared, displayed
  and strung. A MOVE into it stores as much, but for a group that
  holds its own object, where "the maximum length of the group item is
  used"; and the record is passed BY REFERENCE whole. With no
  occurrence a group can have no length: nothing is moved from it or
  into it, and compared it is as spaces are.
  When such a group is referred to, the object "must fall within the
  range integer-1 through integer-2", and otherwise "the behavior is
  undefined". Where what is known of the object shows that it does,
  nothing is added; where it does not, a check is generated before the
  statement, and the run stops there (NEO7, as for a subscript); an
  object that is always outside is reported.
  The occurrences are reached by their subscripts as those of any
  table, up to the most, whatever the object holds. The Language
  Reference has that "the contents of items whose occurrence numbers
  exceed the value of the object are undefined"; here they are storage
  like any other, as they are under GnuCOBOL. The checks count as read
  all that such a group can reach, and as set what a MOVE stores
  whatever the object holds: with an object that is not known, the
  least.
  Not read: UNBOUNDED; an item after the table (a place that varies),
  such a table inside a table, in the FILE SECTION, in an UNTRUSTED
  record, or in storage that is redefined; VALUE in the table; a
  level-88 name on a group above it; and of a group above it:
  reference modification, LENGTH OF, INITIALIZE, ACCEPT, READ ... INTO,
  STRING ... INTO, WRITE ... FROM and passing BY CONTENT.
- **LENGTH OF**, as what a MOVE moves to numeric items: `MOVE LENGTH OF
  item TO n`. It is the bytes of the item, of one occurrence for an
  item in a table (named without its subscripts), as IBM lays the item
  out. To the checks it is that number. Not read: LENGTH OF anywhere
  else (in arithmetic, in a condition, displayed, as an argument);
  moved to an item that is not numeric; of an item with subscripts or
  reference modification; of RETURN-CODE.
  These two, and the literals in hexadecimal notation above, are read
  since 1.2.0; 1.1.1 refuses them.
- **Binary items.** BINARY, COMP, COMPUTATIONAL, COMP-4 and
  COMPUTATIONAL-4 are one usage. An item of 1 to 4 digits is two bytes,
  of 5 to 9 four, of 10 to 18 eight, the high-order byte first, negative
  numbers in two's complement, with no bytes added to align it: the
  layout of the Language Reference. A store is cut to the digits of the
  PICTURE, as the compiler does under its default TRUNC(STD), so the
  checks treat a binary item as any other numeric item: NEO1 reports the
  store that drops digits. `VALIDATE` tests that the value of a binary
  item is one its PICTURE has digits for (every pattern of its bytes is
  a number, but not every number fits), and then its RANGE. See
  [The COBOL it writes](writing.md) for what GnuCOBOL needs to be told.
- **Files.** SELECT ... ASSIGN TO a literal or a name; ORGANIZATION
  SEQUENTIAL, LINE SEQUENTIAL or INDEXED; ACCESS MODE SEQUENTIAL, and
  for an indexed file RANDOM; RECORD KEY, and ALTERNATE RECORD KEY
  without DUPLICATES; FILE STATUS, in an item of two characters or a
  group of two. See [Indexed files](indexed-files.md).
  FD with RECORD CONTAINS n CHARACTERS, BLOCK CONTAINS, LABEL RECORDS,
  RECORDING MODE F, DATA RECORD; and RECORD IS VARYING, with RECORDING
  MODE V, for a sequential file (below).
- **Records of varying length**, written and read: `RECORD IS VARYING IN SIZE
  FROM least TO most CHARACTERS DEPENDING ON item` in the FD of a
  sequential file. The item is an unsigned integer item of
  WORKING-STORAGE or of the LINKAGE SECTION, in no table, with digits
  enough for the most. The most is
  the size of the record as it is described, and what FROM or TO
  leaves out is that size. "The number of bytes in the record must be
  placed into the data item ... before any ... WRITE statement is
  executed": a WRITE writes that many characters of the record, from
  its first, and with FROM all of the record is moved to before. A
  length below the least or above the most writes nothing, and the
  FILE STATUS is 44. Such a file is opened OUTPUT, EXTEND, INPUT or I-O. To
  the checks a WRITE reads the item, and as many characters of the
  record as the item can say (NEO5 where some of them have no value).
  A READ puts the next record into the record area as far as it goes
  and its length into the item ("after the successful execution of a
  READ ... the contents of data-name-1 indicate the number of bytes in
  the record just read"). The rest of the record area is undefined:
  "the portion of the record area which is to the right of the last
  valid character read is undefined"; the interpreter leaves there what
  was there (as GnuCOBOL does) and takes it for storage nothing has
  set. A record longer than the most is cut to it. The status is "00"
  for a record as long as the record description, and "04" for any
  other, which is a READ that found a record all the same: that is the
  IBM compiler's default VLR(STANDARD) ("VLR(STANDARD) checks the size
  of the read record against the declaration of the FD level 01
  clause", Programming Guide, "VLR"), which COBOL Neo assumes as it
  assumes TRUNC(STD); under VLR(COMPAT) a record within the least and
  the most is "00". At the end the item is left as it was. READ ...
  INTO moves as many characters as the record has, by a group move
  ("If the file description entry contains a RECORD IS VARYING clause,
  the implied move is a group move"), so INTO is filled out with
  spaces.
  To the checks a READ that found a record ("00" or "04", NOT AT END,
  or a switch that says so) gives the item a value, and the record as
  many characters as the item says: `record(1:item)` has a value, and
  so has what lies within as many characters as the item is known to
  hold at least (`IF LEN >= 3` before the first three). Where the
  status is known to be "00", the whole record has a value. Anything
  past the length is not known to have one, and NEO5 reports a read of
  it. Once the item is stored into, it says nothing of the record.
  A file that is not records each after its length is not opened: the
  status is 39.
  REWRITE, in a file opened I-O, replaces the record last read with as
  many characters of the record area as the item says. That length
  must be the length of the record replaced, and lie within the least
  and the most; else the status is 44, "an attempt was made to rewrite
  a record to a file and the record was not the same size as the
  record being replaced", and nothing changes. With no READ that found
  a record just before (a REWRITE that failed counts as a statement in
  between) the status is 43. To the checks a REWRITE reads what a WRITE
  reads.
  In the file each record has its length before it, in two bytes with
  the high-order byte first, and two bytes of zero: that is how
  GnuCOBOL lays such a file out, and the interpreter with it. It is
  not a data set of z/OS, where each record and each block of
  recording mode V has a field of four bytes that "are not available
  to you".
  Not read: RECORD IS VARYING
  without DEPENDING ON, RECORD CONTAINS n TO m, and records of
  different lengths under one FD; such records in a LINE SEQUENTIAL or
  an indexed file; an UNTRUSTED record of such a file; an item with
  too few digits for the most; RECORDING MODE U and S. Read since
  1.2.0; 1.1.1 refuses RECORDING MODE V and RECORD IS VARYING.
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
  level-77 items; GOBACK and EXIT PROGRAM. See
  [Called programs](called-programs.md) for what the checks take a CALL
  to do.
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
  level 66; INDEXED BY, and of OCCURS DEPENDING ON what is named
  above; more than 18 digits;
  VALUE on a group; national, DBCS, null-terminated and boolean
  literals (N, NX, G, Z or B before the quotation mark).
- Relative files; of indexed files: ACCESS MODE DYNAMIC, START,
  ALTERNATE RECORD KEY WITH DUPLICATES, a key that is not USAGE
  DISPLAY, and more than one record description; of records of
  varying length what is named above, SORT and MERGE,
  WRITE ... ADVANCING, records of different lengths under one FD.
- ACCEPT from the console or any other name, and of a numeric item from
  the system input; UNSTRING, INSPECT, SEARCH, SET for indexes,
  MOVE CORRESPONDING, NEXT SENTENCE other than in place of the
  statements of an IF, GO TO ... DEPENDING ON, EVALUATE ... ALSO,
  exponentiation, intrinsic functions (but for CURRENT-DATE in a MOVE,
  and MOD), LENGTH OF other than in a MOVE to numeric items, class
  tests other than NUMERIC, SPECIAL-NAMES;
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
([src/reserved.rs](../src/reserved.rs)) is Appendix E, table 83 of IBM's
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
