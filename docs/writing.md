<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# The COBOL it writes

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
  them wrong (see [the differences](gnucobol-differences.md)): ADD or
  SUBTRACT (without GIVING) into a COMP-3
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
  ([tests/programs/nested.cbl](../tests/programs/nested.cbl)).
- GnuCOBOL's DISPLAY and ACCEPT have exception phrases of their own,
  and the IBM compiler's have none; so `ON EXCEPTION DISPLAY "..." NOT
  ON EXCEPTION ...` is read by GnuCOBOL with the NOT ON EXCEPTION
  belonging to the DISPLAY (the seventh of
  [the differences](gnucobol-differences.md)). COBOL
  Neo reads it as IBM does and closes such a DISPLAY with END-DISPLAY,
  so that GnuCOBOL reads the same.
- Numeric-edited items are written as they stand. Five shapes of their
  PICTURE come out otherwise under GnuCOBOL 3.2 than the Language
  Reference has them (the fourteenth to the eighteenth of
  [the differences](gnucobol-differences.md)); a note, `NEO-GNUCOBOL`, stands at each such item. And where a
  MOVE into such an item drops digits because TRUNCATED says so, a note
  stands at the MOVE (the nineteenth).
- A literal in hexadecimal notation is written as it was written, its
  digits as they stand, after `X"`. GnuCOBOL 3.2 takes it for the bytes
  written, as the interpreter does. Every byte from 00 to FF, given as
  a VALUE, is displayed the same under both, compares the same with
  the byte before it, and is the same written to a file and read
  back; and such literals moved, compared, strung, in an EVALUATE and
  as the values of level-88 names do the same under both
  ([tests/programs/hexliterals.cbl](../tests/programs/hexliterals.cbl)),
  as do those of bytes taken at random in the generated programs
  ([Stress tests](stress-tests.md)). So no note stands at such a
  literal. `NEO-GNUCOBOL` marks a place
  where GnuCOBOL does otherwise than COBOL says, and here it does what
  COBOL says, on its machine. What is not the same is the machine. The
  Language Reference has two digits for "one character in a
  single-byte character set (EBCDIC or ASCII)". On z/OS that is
  EBCDIC: `X'C3C5C5F0F1'` is the characters CEE01 there (by the tables
  of iconv for IBM-037 and IBM-1047; not run on z/OS). On the ASCII
  machine the tests run on, those five bytes are no characters, and
  "CEE01" is `X"4345453031"`. A literal written in hexadecimal for
  the characters it stands for, compared with data that is ASCII now,
  no longer matches; one written for bytes that are no characters
  (LOW-VALUES spelled out, a packed number, a token that a service
  hands back) is the same bytes as before. COBOL Neo cannot tell which
  was meant, and changes neither. This is of a kind with the collating
  order: EBCDIC, which is not measured here (see
  [Verification](verification.md)).
- A record of a LINE SEQUENTIAL file is written as it stands. Where it
  holds a byte below a space (after LOW-VALUES, in a packed or binary
  item, from a literal in hexadecimal notation), GnuCOBOL 3.2 does not
  write it, and gives status 71, unless it is run with
  `COB_LS_VALIDATE=false` (the twentieth of
  [the differences](gnucobol-differences.md)). A note, `NEO-GNUCOBOL`,
  stands at the first packed or binary item of such a record, and says
  as well what holds under any compiler: a byte that is the newline
  character ends the line when the file is read back, and spaces at
  the end of a record are not written (Programming Guide, "Control
  characters in line-sequential files" and "Describing the structure
  of a line-sequential file"). LOW-VALUES and literals in hexadecimal
  notation get no note.
- OCCURS DEPENDING ON is written with its least and its most
  (`OCCURS 1 TO 5 TIMES DEPENDING ON N`, also where the source left the
  least out), and LENGTH OF as it stands. Before a statement that
  refers to a group as long as an object makes it, where the object is
  not known to lie within the least and the most, a check is written,
  as before a subscript: `IF N < 1 OR N > 5`, a DISPLAY that names the
  object, the table and the line, MOVE 16 TO RETURN-CODE and STOP RUN.
  GnuCOBOL 3.2 takes such groups as the interpreter does, at every
  length they can have ([tests/programs/odo.cbl](../tests/programs/odo.cbl)),
  but for one comparison (the twenty-first of
  [the differences](gnucobol-differences.md)).
- RECORD IS VARYING and RECORDING MODE V are written as they stand.
  GnuCOBOL 3.2 writes such a file as the interpreter does, byte for
  byte, at every length from the least to the most, and answers a
  record that is too short with status 44 as the Language Reference
  has it ([tests/programs/varying.cbl](../tests/programs/varying.cbl)).
  A record that is too long it writes cut to the most, with status 00
  (the twenty-second of [the differences](gnucobol-differences.md)): a
  note, `NEO-GNUCOBOL`, stands at each WRITE to such a file whose
  length is not known to be within the most. Read back, the length,
  the characters read and what INTO gets are the same under both; but
  a record shorter than the record description is "00" to GnuCOBOL,
  where the IBM compiler's default VLR(STANDARD), and the interpreter,
  give "04" (the twenty-third of the differences). A note stands at the
  FD of such a file that is read and whose records can be shorter than
  its description. GnuCOBOL also looks into such a file when it opens
  it for input, and opens some that the interpreter opens (the
  twenty-fourth). And it rewrites only a record as long as the record
  description, where the interpreter, as the Language Reference has
  it, rewrites any record at the length it has (the twenty-fifth); a
  note stands at each REWRITE of such a file whose records can be
  shorter than its description.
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
  make (see "Read again" in [Stress tests](stress-tests.md)). One
  kind of translation is left out: where a test COBOL Neo wrote reads
  a binary item that holds more than its PICTURE has digits for. Such
  a test reads the item as it is, which in the interpreter only a
  generated statement may. Read again it is a statement like any
  other, and the interpreter stops there, as it does for any such
  read. That is so of a VALIDATE of a binary item (the test it becomes
  is whether the value is one the PICTURE has digits for), and of the
  check written for a binary subscript or for a binary object of
  OCCURS DEPENDING ON, when the item was given such a value through
  the group it lies in: the check stops the run, under GnuCOBOL too,
  and the translation read again stops at the check as at a read
  nothing defines.
- A source map (JSON) beside it: for each line written, the line of the
  source it came from and whether it was carried over (`source`),
  generated for a Neo construct on that line (`generated`), a comment
  (`comment`), or a header COBOL Neo writes (`structure`, line 0). A
  line that came from a copybook has a `file` as well, the copybook, and
  its line is the line there. The words that continue or close a
  statement (ELSE, ON SIZE ERROR, END-IF) point at the line where the
  statement begins.
