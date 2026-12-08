<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Where GnuCOBOL 3.2 and the reference interpreter differ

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
[gnucobol-reports/](../gnucobol-reports/). Both go away with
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
   under [gnucobol-reports/](../gnucobol-reports/). The cause is in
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
    new key. Reported on 2026-12-06 as GnuCOBOL bug
    [#1314](https://sourceforge.net/p/gnucobol/bugs/1314/); the report
    is under [gnucobol-reports/](../gnucobol-reports/). It is GnuCOBOL's
    handler for Berkeley DB that does this, the one of the GnuCOBOL
    used here: in `indexed_rewrite` (libcob/fileio.c) the branch for
    the ISAM handlers tests the key and returns 21, and the branch for
    BDB has no such test, in the 3.2 release and the 3.x branch alike;
    in trunk the same is `ix_bdb_rewrite` (libcob/fbdb.c). That is from
    reading the source (at r5794); only 3.2.0 with BDB was run.
11. OPEN EXTEND of an indexed file, then WRITE of a key below the
    highest in the file. The Language Reference puts the file after the
    record with the highest key and has WRITE add records "as if the
    file were opened OUTPUT", in ascending order; that a lower key is
    then a sequence error (21) is what the interpreter makes of this,
    not a sentence of the Reference. GnuCOBOL writes the record where
    its key puts it.

12. `CALL 'CEE3ABD'` or `CALL 'CEE3AB2'` (see [Called programs](called-programs.md)). Under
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
    there. This is GnuCOBOL's bug
    [#1278](https://sourceforge.net/p/gnucobol/bugs/1278/), reported by
    another on 2026-10-30 for 3.2.0 and for the development branch
    (r5751) alike, and open on 2026-12-06. It was found here without
    knowing of that report.
16. A 0 or a / inside the string of Z, * or floating characters of an
    edited PICTURE, or just after it (`ZZ/ZZ/ZZ`, `ZZ0ZZ9`, `--/--9`).
    The Language Reference has "any simple insertion symbols (B 0 / ,)
    within or to the immediate right of the string" be "part of the
    string": while the number has not begun they are not written, and
    123 comes out of `ZZ/ZZ/ZZ` as `    1/23`. GnuCOBOL leaves a comma
    or a B out there, and writes the 0 and the / always: `  / 1/23`.
    After a 9 or the decimal point (`Z9/99/99`), or with no digit
    position after them (`ZZZ0`), both write the same. Reported on
    2026-12-06, for strings of Z and *, as GnuCOBOL bug
    [#1315](https://sourceforge.net/p/gnucobol/bugs/1315/); the report
    is under [gnucobol-reports/](../gnucobol-reports/). GnuCOBOL's
    development branch has this routine written anew
    (`optimized_move_display_to_edited` in libcob/move.c, r5794): there
    a 0 or a / in a floating string gives way, and in a string of Z or
    * it is still written. That is from reading the source, not from
    building it.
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
20. A record of a LINE SEQUENTIAL file with a control character in it,
    a byte from X"00" to X"1F". IBM's Programming Guide has that
    "control characters other than newline are treated as data and are
    part of the record", and so the interpreter writes and reads them,
    with status 00. GnuCOBOL 3.2 does not WRITE such a record: status
    71, and nothing goes to the file, for each of the 32 bytes. It
    reads a line that has one, the record there all the same, with
    status 09; but a backspace, a tab, a form feed, X"0F" and X"1B" it
    reads with 00. This is a setting of GnuCOBOL's runtime and no
    fault of it: `COB_LS_VALIDATE`, by which data is "validated as it
    is read (status 09) / written (status 71)", true by default "per
    COBOL 2022" (its runtime.cfg). Run with `COB_LS_VALIDATE=false`,
    GnuCOBOL writes and reads all 256 bytes as the interpreter does.
    Such bytes come of LOW-VALUES and of a packed or binary item in
    the record (a packed 123 is X"123C"), so the difference is older
    than what found it: literals in hexadecimal notation, read since
    2026-12-06, with which every byte was written to a file that day.
    Translated as written. Since 2026-12-08 a note stands at the first
    packed or binary item of a record of a LINE SEQUENTIAL file.
21. A group of no length, compared with ZERO. A table of OCCURS
    DEPENDING ON whose object is zero leaves the group above it with
    no character. The Language Reference gives a figurative constant
    that is compared with an item the length "1 or the number of
    character positions in the associated data item, whichever is
    greater", and has the shorter operand of a comparison "extended to
    the right with enough spaces": one space against one "0", which
    is below it. So the interpreter has it, and so has GnuCOBOL for
    SPACE (equal), QUOTE, LOW-VALUE, HIGH-VALUE and ALL of a literal.
    Compared with ZERO, GnuCOBOL has the group equal. Found on
    2026-12-06, the day such tables were first read, by comparing a
    group of no length with each figurative constant under both; the
    interpreter had all of them equal until then, and was put right by
    the Reference. Translated as written, with no note.
22. WRITE of a record longer than the most its file has, in a file of
    records of varying length (RECORD IS VARYING ... DEPENDING ON).
    The Language Reference has status 44 for "an attempt ... to write
    or rewrite a record that was larger than the largest or smaller
    than the smallest record allowed by the RECORD IS VARYING clause",
    and so the interpreter answers both, writing nothing. GnuCOBOL 3.2
    answers a record that is too short with 44, and writes one that is
    too long cut to the most, with status 00. Found on 2026-12-06, the
    day such files were first written, by writing every length from
    none to past the most under both. Translated as written; a note
    stands at each WRITE whose length is not known to be within the
    most.
23. READ of a record shorter than its record description, from a file
    of records of varying length (a record of 12 characters, in a file
    `RECORD IS VARYING IN SIZE FROM 10 TO 80` whose record is `PIC
    X(80)`). The IBM compiler, under its default VLR(STANDARD), gives
    "04", a record length conflict, since it "checks the size of the
    read record against the declaration of the FD level 01 clause"
    (Programming Guide, "VLR"); and the record area past the record is
    undefined. The interpreter follows that default. GnuCOBOL 3.2
    gives "00" for a record within the least and the most of RECORD IS
    VARYING, as IBM's VLR(COMPAT) does; below the least, and above the
    most, it gives "04" as well. The length it puts into the item, the
    characters it reads, and what INTO gets are the same under both.
    So a program that tests the status for "00" takes such a record
    for one of the whole length under GnuCOBOL, and for a conflict
    under IBM's default. Found on 2026-12-08, when such files were
    first read; the question of which option to follow was the
    user's, who chose IBM's default. A note stands at the FD of such a
    file that is read and whose records can be shorter than its
    description.
24. OPEN INPUT of a file of records of varying length. GnuCOBOL 3.2
    looks into the file as it opens it: it gives 39 where the first
    record is shorter than the least or longer than the most of RECORD
    IS VARYING, and 39 for a file that the same run opened for output
    and left empty, every WRITE having been refused with 44 (a file
    left empty by a run that wrote nothing, or by another run, it
    opens). The interpreter opens both, and reads the first record of
    the first with "04". It gives 39 to a file that is not records
    each after its length (a length or a record cut short, or bytes
    that are not the two zeros), which GnuCOBOL opens when the first
    record is whole, and reads as far as the bytes go. Found on
    2026-12-08, the second by the generated programs: one in which
    every WRITE was refused, then read back. Translated as written;
    the generated programs write a record before they read such a file
    back.
25. REWRITE of a record of a file of records of varying length that is
    shorter than the record description, at the length it has (a
    record of 4 characters, read and rewritten with the item at 4, in a
    file `FROM 3 TO 6` whose record is `PIC X(6)`). The Language
    Reference has 44 only where "the record was not the same size as
    the record being replaced", and so the interpreter rewrites it.
    GnuCOBOL 3.2 rewrites only a record as long as the record
    description, and gives 44 for a shorter one, at its own length or
    not. Where both refuse they give the same status, in the same
    order: 49 for a file not open I-O, then 43 with no READ just
    before (a REWRITE that failed counts as one in between), then 44.
    Found on 2026-12-08, the day such records were first rewritten.
    Translated as written; a note stands at each REWRITE of such a
    file.

The last seventeen are translated as they are written, so there a
translation under GnuCOBOL does what GnuCOBOL does, and the generated
tests keep away from the ninth to the eleventh and from the thirteenth
on (of the twenty-third, by showing what a READ found, never the
status it gave; of the twenty-fifth, by rewriting only records of
eight characters, the length of the description). For the fourteenth
to the eighteenth a note, `NEO-GNUCOBOL`, stands at each item of such
a PICTURE, for the twentieth at a packed or binary item, for the
twenty-second at the WRITE, for the twenty-third at the FD, and for
the twenty-fifth at the REWRITE. Of the seventeen, the tenth and the
sixteenth have been reported from here (#1314 and #1315), and the
fifteenth GnuCOBOL has from another (their #1278).

The sixteenth to the nineteenth were found on 2026-12-06, after 1.1.0
was out, by making PICTUREs at random and moving numbers into them
under both (see [Stress tests](stress-tests.md)). Version 1.1.0 has no
note for them,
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
