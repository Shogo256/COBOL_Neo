<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Verification

Measured on 2026-12-08, Linux x86-64, rustc 1.99.1, `cobc (GnuCOBOL) 3.2.0`
with `-std=default -fbinary-size=2-4-8`, cyclonedx-cli 0.30.0.
`cargo test` runs 321 tests; all
pass.

Wherever a suite below runs a translation both in the reference
interpreter and under GnuCOBOL, the translation is also given back to
COBOL Neo as a source, and must run in the interpreter as the program
it was written from (but for the one translation named in
[The COBOL it writes](writing.md)).

| Suite | Tests | What it shows |
|---|---|---|
| `src` (unit) | 30 | decimal arithmetic against i128, rounding modes, the lexer (literals in hexadecimal notation among it: read, continued over six lines, and ten that are none refused; an alphanumeric literal of 160 bytes read and one of 161 refused), the numbering of lines through copybooks, the reserved words, the table of ICSF entry points; numeric editing: the 30 examples of the Language Reference, 17 pictures that are none, and the shapes GnuCOBOL writes otherwise told from those beside them |
| `tests/accept.rs` | 6 | FUNCTION CURRENT-DATE at three instants, moved whole and in part, three ways that agree, with the digits let go to a number and five things refused; ACCEPT: the date and the time at five instants (a leap day, the last second of a year, the first day of a century) and four inputs (lines cut and filled out, an empty one, none), each run three ways that agree, GnuCOBOL being given the same date and input; digits dropped, and reported; an UNTRUSTED record accepted into; six things refused |
| `tests/binary.rs` | 7 | binary items: every spelling and size written to a file and compared byte for byte with what GnuCOBOL writes; stores cut to the PICTURE, and reported; group moves; VALIDATE of a binary item; a value past the PICTURE stopping the interpreter; seven things refused; the note for GnuCOBOL |
| `tests/call.rs` | 13 | CALL and the LINKAGE SECTION: five sets of programs run three ways that agree (the translations in the reference interpreter and, in one executable, under GnuCOBOL; and the sources as they stand under GnuCOBOL), with BY REFERENCE and BY CONTENT, storage kept and cancelled, nested calls, STOP RUN and RETURN-CODE from a called program, RETURN-CODE read after a CALL, a called program with a file; a literal in hexadecimal notation passed BY CONTENT as its bytes; what the checks take a CALL to do; 19 things refused; seven things COBOL does not define, stopping the interpreter |
| `tests/checks.rs` | 96 | each of the eight checks finds what it should and is quiet on sound code; the three levels; 39 unsupported constructs refused with their line; a tab that takes text past column 72 named, in the warning and in the error that follows from what was cut; for NEO6, seven statements that read a FILE STATUS and so have looked at it, and six that have not, each held against what the monitor of the interpreter sees in a run; a loop that fills a table only by statements sure to store; VALIDATE refused where it cannot name an item; NEXT SENTENCE reported, and followed to after the period, as a run goes; FUNCTION MOD's range, a second argument that can be zero, and six things that are no argument of it; a literal in hexadecimal notation taken for the characters it stands for (NEO8, and a FILE STATUS tested by `X"3030"`), and 14 such literals that are not read refused with their line |
| `tests/copy.rs` | 13 | COPY and REPLACING: six programs with copybooks run three ways that agree (the translation in the reference interpreter and under GnuCOBOL, and the source as it stands under GnuCOBOL, which carries out the COPY itself); 15 REPLACING phrases against the text written out, three of them with literals in hexadecimal notation; findings, refusals, the source map and messages name the copybook and its line; 12 COPY statements that cannot be carried out, refused |
| `tests/differential.rs` | 24 | 23 written programs and the README example: the reference interpreter and the generated COBOL under GnuCOBOL display the same, leave the same files, exit the same; one of them has a statement closed just before a NOT phrase of the statement around it, for each of ten kinds of statement; one has every byte from 00 to FF in literals in hexadecimal notation, displayed, compared, and written to a file and read back, and such literals moved, strung, in an EVALUATE and as level-88 values, one of them of 320 digits continued over lines; one has tables of OCCURS DEPENDING ON, with the groups above them sent, received, compared, displayed and strung at every length they can have, LENGTH OF, and level-88 names on a group; and in one the check written for the object of such a table stops the run, under GnuCOBOL as in the interpreter; one writes a file of records of varying length, at every length from none to the most, with FROM and after OPEN EXTEND, leaves the same file byte for byte, and reads it back, each record as long as it is and by INTO, and rewrites the records of the most characters |
| `tests/generated.rs` | 7 | 104 generated programs, 3,600 arithmetic statements, compared the same way; and 24 more, each also shared out between a program and one it calls, which together must display what the one displays |
| `tests/edited.rs` | 5 | numeric-edited items: the 30 examples of the Language Reference moved and displayed in the reference interpreter, 28 of them also under GnuCOBOL; 18 lines of every way such an item is used, the same under GnuCOBOL; what the PICTURE has no place for reported, and dropped in a run only where it was; when such an item has a value; 23 things refused |
| `tests/gnucobol_differences.rs` | 27 | the twenty-five differences listed in [gnucobol-differences.md](gnucobol-differences.md), as they stand, and that the first, the sixth (in a comparison, and in a range of EVALUATE, of a level-88 name, of VALIDATE), the seventh and the eighth do not reach a translated program |
| `tests/indexed.rs` | 9 | indexed files: one file read and written one after the other and by key, in every state it can be in, with the status each statement should leave (47 lines of statuses and records, the same under GnuCOBOL); the file as the interpreter keeps it, and what is not such a file refused with 39; what is written; a record there only when the READ found it; a file with an alternate key read by it, written, rewritten and deleted from, no value of the key there twice (29 lines, the same under GnuCOBOL); what a READ by an alternate key reads; a file with a value of the key twice refused with 39; 23 things refused |
| `tests/odo.rs` | 8 | OCCURS DEPENDING ON: nothing added where the object is known to lie within the least and the most; a check written where it is not, which stops the run past the most and below the least, under GnuCOBOL too; an object always outside reported; what a MOVE into such a group has set, held against what the monitor of the interpreter sees in a run; a record with such a table passed BY REFERENCE whole, and such a table in the LINKAGE SECTION of a called program, each three ways; 29 things refused. LENGTH OF moved to numeric items, the same under GnuCOBOL, written as it stands, a number to the checks, and eight things refused |
| `tests/initialize.rs` | 4 | INITIALIZE: a record with FILLER, a redefinition, a table and three usages, against GnuCOBOL; what it sets counted as set and no more; a validated record no longer validated; five phrases refused |
| `tests/refmod.rs` | 7 | reference modification: read, stored into, compared, after subscripts and qualifiers, run three ways that agree; which characters have a value; characters of an UNTRUSTED record; with items for the start and the length, three ways, the checks generated and left out where a loop keeps its counter within the item; a start or a length outside the item stopping the run four ways with RETURN-CODE 16, reported where it is known and where no check can be put; what the checks take such characters to read and to set; 20 things refused |
| `tests/sections.rs` | 12 | sections: four programs run three ways that agree (as for COPY); names that two sections have, and the nine ways a name cannot be told apart, refused; what is written; NEO2 on a section and on a THRU; the checks following a performed section; EXIT PARAGRAPH and EXIT SECTION three ways, an EXIT SECTION that leaves a PERFORM, and the checks following an EXIT |
| `tests/string.rs` | 6 | STRING: 29 lines of every way it is written (delimiters, a POINTER, overflow, a STRING that just fills its receiver, one inside ON OVERFLOW of another), the same in the reference interpreter and under GnuCOBOL; NEO1 where the fields may not fit and nothing answers it, and a run dropping characters only where it was reported; what is read and which characters have a value afterwards; what was known of the receiver and the POINTER ended, a switch among it; 20 things refused |
| `tests/stress.rs` | 10 | fuzzing, soundness against a monitored run (arithmetic and tables, files, indexed files, VALIDATE and discriminators), every translation made there read again and run, programs cut into copybooks, programs put into sections, numeric-edited PICTUREs made at random, scale, and a run that goes ever deeper, at the weak strength (see [Stress tests](stress-tests.md)) |
| `tests/switches.rs` | 10 | switches: a program that turns the FILE STATUS into a result and the result into its end-of-file switch, written four ways, with nothing reported and run three ways that agree; an error left unanswered, a record used outside the test, a switch stored into, a file read again, each reported, and three of them seen to happen in a run; a switch of three values; ZERO and SPACE as values; VALUE counting only in a program that ends the run; CEE3ABD and CEE3AB2; a switch and a status written in hexadecimal notation followed as those written in characters |
| `tests/varying.rs` | 6 | records of varying length, written, read and rewritten: what a WRITE reads (the item that gives the length, and that much of the record); what a READ fills (as many characters as the length, the whole record under "00", what lies within a length known to be at least so much, and nothing once the length was stored into), each held against what the monitor of the interpreter sees in a run; files that are not such files not opened; a record rewritten at its length, and not at another, nor with no READ before; the notes for GnuCOBOL where the length may pass the most (none where it is tested first) and at each REWRITE; 20 things refused |
| `tests/systems.rs` | 3 | three whole programs written in COBOL Neo (see below) |
| `tests/legacy.rs` | 3 | three older-style programs that trip the checks: translated at `warn`, refused at `strict`, and under GnuCOBOL the translation does what the original does |
| `tests/cli.rs` | 15 | the commands, exit statuses, the source map line by line, the CBOM and its validation against the CycloneDX 1.6 schema, the note and the option for rounding under GnuCOBOL, the first example of the README; copybooks found beside the source, with `-I` and in a library, a copybook not found stopping every command, and the CBOM reading copybooks; `run` with the programs that are called, with the standard input and with `--now` |

The **reference interpreter** ([src/interp.rs](../src/interp.rs)) runs the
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
eighth of [the differences](gnucobol-differences.md).

Without GnuCOBOL on the path, or without `cyclonedx` for the one test
that validates the CBOM, the tests that need them fail; they do not skip.
Both are in `shell.nix`.

The same checks are tied to the parts of the code in
[steward.ledger](../steward.ledger) and run with `steward verify`, which
records them in `steward.history`.

## Three systems

Under [systems/](../systems/) are three whole programs written in COBOL Neo,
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
[systems/tools/model.py](../systems/tools/model.py) states the rules of each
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

## What has not been measured

- IBM Enterprise COBOL, and the Fujitsu and Hitachi compilers: neither the
  input they accept nor how the generated COBOL behaves under them.
- EBCDIC. Collating order, the zone a sign is kept in, and the
  characters that the bytes of a literal in hexadecimal notation are,
  are those of an ASCII machine.
- Programs written by hand that are larger than the tests: the longest
  is the clearing system, 767 lines. The 153,462 lines of the stress
  tests are generated, the same few statements over and over, and show
  that size alone does not stop COBOL Neo, not how a real program of
  that size fares. Speed has been measured on that program only.
- GnuCOBOL versions other than 3.2.0, and `-std` settings other than
  `default`.
- What the checks take a CALL to do (see [Called programs](called-programs.md)) against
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
