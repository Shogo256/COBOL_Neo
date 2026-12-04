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

This is version 0.1, an early release. It covers a part of COBOL, named
below, and that part is narrower than most COBOL in use: COPY, sections,
COMP and BINARY items and CALL are not read yet. Anything outside it is
refused with its line, never passed through unread.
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
cobneo run FILE [--level LEVEL]        run in the reference interpreter
cobneo cbom FILE... [-o BOM.json]      list calls to ICSF cryptography

--keep-gnucobol-rounding               (check, build, run) see "The COBOL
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
   an overflow, nor `ON SIZE ERROR` a lost fraction.
2. **NEO2, control flow.** GO TO, ALTER, and PERFORM ... THRU.
3. **NEO3, unvalidated input.** An item of an `UNTRUSTED` record used as
   the source of a MOVE, in arithmetic, or as a subscript before
   `VALIDATE` has passed it. Looking at it (a condition, DISPLAY) is
   allowed. A new READ, or any store into the record, makes it unvalidated
   again.
4. **NEO4, discriminated REDEFINES.** With
   `REDEFINES x DISCRIMINATED BY item`, either view of the storage read
   outside an IF or EVALUATE that tests the item. Storing is not reading.
   Storing into the discriminator closes the branch.
5. **NEO5, uninitialised read.** An item read on some path before
   anything stored into it, and with no VALUE. Followed byte by byte, so a
   group with one unset FILLER is found, and a REDEFINES shares what was
   stored.
6. **NEO6, unchecked FILE STATUS.** After OPEN, READ, WRITE, REWRITE or
   CLOSE, the status item not looked at before the next such statement
   sets it again or the program ends. A file with no FILE STATUS at all is
   reported once. `AT END` is not a look at the status.
7. **NEO7, subscript range.** A subscript that is always outside its
   table is a finding. One that cannot be decided gets a range check in
   the generated COBOL (a note, not a finding); in range it changes
   nothing, out of range it displays a message and stops with
   RETURN-CODE 16. Where no check can be placed (the subscript is in the
   right side of AND or OR, a WHEN, or the condition of a loop) that is a
   finding.
8. **NEO8, mismatched MOVE.** Alphanumeric items, groups, alphanumeric
   literals and figurative constants other than ZERO moved to numeric
   items; numeric items and literals moved to alphanumeric items or
   groups.

The checks follow control as COBOL does: falling through paragraphs, into
performed ones (with what is known at each PERFORM), round loops, along
GO TO, and where ALTER can send one.

What they do not do, in 0.1:

- NEO5 errs on the side of reporting. A table counts as holding values
  only where that is sure: an element stored through a literal subscript;
  the same element again while its subscript has not changed; or every
  element, after a loop that goes FROM 1 BY 1 (or FROM n BY -1) through
  the whole table and stores into it on every round, not under a
  condition. A loop bounded by a data item, or a table filled by
  statements scattered over paragraphs, is reported though it may be
  sound. A loop that may run no times is not taken to have assigned
  anything.
- NEO1 does not look at the item named by REMAINDER, and does not report
  alphanumeric data cut on the right.
- NEO4 asks only that the discriminator is tested, not which value
  belongs to which view.
- VALIDATE tests numeric items only (`IS NUMERIC`, then `RANGE`).
  Alphanumeric items pass as they are. Storage that is redefined is not
  covered by VALIDATE of the record around it: validate each view under
  the test of its discriminator. VALIDATE of data in a table is refused.
- A statement that stores into an item and uses it as a subscript further
  on in the same statement is checked with the value before the store.

## The COBOL it reads

Fixed format (columns 1 to 6 ignored, an indicator in 7, text in 8 to 72),
the IBM Enterprise COBOL dialect.

- **Structure.** One program in a file. IDENTIFICATION DIVISION with
  PROGRAM-ID; ENVIRONMENT DIVISION with FILE-CONTROL; DATA DIVISION with
  FILE SECTION and WORKING-STORAGE SECTION; PROCEDURE DIVISION with
  paragraphs.
- **Data.** Levels 01 to 49 and 77, and 88 (condition names, with THRU).
  PIC 9, S, V and X, up to 18 digits. USAGE DISPLAY and COMP-3
  (PACKED-DECIMAL), also on a group. VALUE. OCCURS n TIMES, nested.
  REDEFINES. Qualification with OF and IN.
- **Files.** SELECT ... ASSIGN TO a literal or a name; ORGANIZATION
  SEQUENTIAL or LINE SEQUENTIAL; ACCESS MODE SEQUENTIAL; FILE STATUS.
  FD with RECORD CONTAINS n CHARACTERS, BLOCK CONTAINS, LABEL RECORDS,
  RECORDING MODE F, DATA RECORD.
- **Statements.** MOVE; COMPUTE (+ - * / and parentheses); ADD,
  SUBTRACT, MULTIPLY and DIVIDE with TO, FROM, BY, INTO, GIVING,
  REMAINDER, ROUNDED (and ROUNDED MODE IS ...), ON SIZE ERROR; IF;
  EVALUATE with one subject (THRU, NOT, ANY, OTHER, TRUE, FALSE); PERFORM
  of paragraphs and inline, with TIMES, UNTIL, VARYING, THRU, WITH TEST;
  GO TO; ALTER; OPEN, READ (INTO, AT END), WRITE (FROM), REWRITE, CLOSE;
  DISPLAY; STOP RUN; GOBACK; EXIT; CONTINUE; SET condition-name TO TRUE.
- **Conditions.** Relations in symbols or words, IS NUMERIC, IS POSITIVE /
  NEGATIVE / ZERO, condition names, AND, OR, NOT, parentheses, and
  abbreviated relations (`A = 1 OR 2`).

COBOL Neo adds `NEO`, `UNTRUSTED`, `RANGE low THRU high`,
`VALIDATE ... INVALID ... NOT INVALID ... END-VALIDATE`,
`DISCRIMINATED BY`, and `TRUNCATED` after a receiving item. These words
are read by their place and are not reserved: COBOL that uses them as
data names is still read as COBOL.

## What it does not read

Each of these is an error naming the line; nothing is skipped silently.

- COPY and REPLACE; EXEC SQL, EXEC CICS; CALL and parameters (LINKAGE
  SECTION, PROCEDURE DIVISION USING); nested or several programs;
  sections and DECLARATIVES in the PROCEDURE DIVISION.
- USAGE COMP, BINARY, COMP-1, COMP-2, COMP-5, INDEX, POINTER; edited
  pictures and PIC A; SIGN, JUSTIFIED, BLANK WHEN ZERO, SYNCHRONIZED;
  level 66; OCCURS DEPENDING ON and INDEXED BY; more than 18 digits;
  VALUE on a group; hexadecimal and national literals.
- Indexed and relative files, variable-length records, SORT and MERGE,
  WRITE ... ADVANCING, records of different lengths under one FD.
- ACCEPT, INITIALIZE, STRING, UNSTRING, INSPECT, SEARCH, SET for indexes,
  MOVE CORRESPONDING, NEXT SENTENCE, GO TO ... DEPENDING ON, EVALUATE ...
  ALSO, exponentiation, reference modification, intrinsic functions,
  class tests other than NUMERIC, SPECIAL-NAMES.
- Free format; debugging lines; a word continued over a line (literals
  may be continued).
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

## The COBOL it writes

- Fixed format, statements one to a line, nesting shown by indentation,
  every IF, EVALUATE and conditional statement closed by its END-.
- The original names, level numbers and comments. Sentences end where
  they ended.
- No CALL, no COPY, no library: `VALIDATE` becomes IF ... IS NOT NUMERIC
  and range tests on an item named `NEO-VALID-FLAG`, added to
  WORKING-STORAGE; a subscript check becomes an IF with DISPLAY, MOVE 16
  TO RETURN-CODE and STOP RUN.
- One statement is not written as it stands: ADD or SUBTRACT (without
  GIVING) into a COMP-3 item with `ROUNDED` and no MODE gets
  `MODE IS NEAREST-AWAY-FROM-ZERO`, which is what ROUNDED means, written
  out. GnuCOBOL 3.2 does not round such a statement otherwise (see
  below), so here the translation of an old program rounds where the
  original compiled by GnuCOBOL 3.2 does not. This is never done
  silently: each such statement gets a note, `NEO-GNUCOBOL`, at its line.
  With `--keep-gnucobol-rounding` the statement is written as it stands
  (and the note says that it will not round), for a translation that does
  under GnuCOBOL 3.2 exactly what the original does.
- A source map (JSON) beside it: for each line written, the line of the
  source it came from and whether it was carried over (`source`),
  generated for a Neo construct on that line (`generated`), a comment
  (`comment`), or a header COBOL Neo writes (`structure`, line 0). The
  words that continue or close a statement (ELSE, ON SIZE ERROR, END-IF)
  point at the line where the statement begins.

## Cryptography: an inventory

`cobneo cbom` lists the ICSF callable services a source names: in
`CALL 'CSNBSAE'`, and in other literals (how a dynamic CALL gets its
target). It writes a CycloneDX 1.6 cryptography bill of materials: a
`cryptographic-asset` for each service, with the file and line of each
occurrence. It reads tokens only, so it works on programs the translator
refuses (CALL is not translated in 0.1).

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
expansion to ICSF and PKCS #11 are planned for 0.2.

## Verification

Measured on 2026-12-05, Linux x86-64, rustc 1.99.1, `cobc (GnuCOBOL) 3.2.0`
with `-std=default`, cyclonedx-cli 0.30.0. `cargo test` runs 125 tests; all
pass.

| Suite | Tests | What it shows |
|---|---|---|
| `src` (unit) | 16 | decimal arithmetic against i128, rounding modes, the lexer, the reserved words, the table of ICSF entry points |
| `tests/checks.rs` | 69 | each of the eight checks finds what it should and is quiet on sound code; the three levels; 36 unsupported constructs refused with their line |
| `tests/differential.rs` | 16 | 15 written programs and the README example: the reference interpreter and the generated COBOL under GnuCOBOL display the same, leave the same files, exit the same |
| `tests/generated.rs` | 6 | 104 generated programs, 3,600 arithmetic statements, compared the same way |
| `tests/gnucobol_differences.rs` | 5 | the five differences listed below, as they stand, and that the first does not reach a translated program |
| `tests/legacy.rs` | 3 | three older-style programs that trip the checks: translated at `warn`, refused at `strict`, and under GnuCOBOL the translation does what the original does |
| `tests/cli.rs` | 10 | the commands, exit statuses, the source map line by line, the CBOM and its validation against the CycloneDX 1.6 schema, the note and the option for rounding under GnuCOBOL, the first example above |

The **reference interpreter** ([src/interp.rs](src/interp.rs)) runs the
lowered program with exact decimal arithmetic and keeps storage as bytes:
zoned decimal with the sign in the zone of the last digit, packed decimal
with the sign in the last half-byte, as GnuCOBOL lays them out on an ASCII
machine. The generated programs take 12 items of 1 to 18 digits, zoned
and packed, signed and unsigned, with values at the edges (zero, the
largest, one unit, a half), and run MOVE, COMPUTE and every form of the
four arithmetic statements over them, with each rounding mode and with
and without ON SIZE ERROR; every result is displayed and, at the end, the
bytes of all items. Once, with `COBNEO_GEN_SCALE=15`, 1,560 such programs
(54,000 statements) were run and agreed.

Without GnuCOBOL on the path, or without `cyclonedx` for the one test
that validates the CBOM, the tests that need them fail; they do not skip.
Both are in `shell.nix`.

The same checks are tied to the parts of the code in
[steward.ledger](steward.ledger) and run with `steward verify`, which
records them in `steward.history`.

### Where GnuCOBOL 3.2 and the reference interpreter differ

The differential tests found these; `tests/gnucobol_differences.rs` shows
each one. The first does not reach a translated program unless asked to:
COBOL Neo writes the rounding mode out and says so in a note, GnuCOBOL
then rounds, and the generated tests cover such statements. (So for this one statement the translation of an old
program does what COBOL says, where the original compiled by GnuCOBOL 3.2
does not.) The other four are translated as they are written, and the
generated tests keep away from the second and third. The first and the
fourth look like faults in GnuCOBOL; they have not been reported to its
maintainers yet.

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

Two things in the interpreter follow GnuCOBOL rather than any standard,
and are part of what was compared: a quotient carries 38 more digits and
is then cut off (so `1 / 3 * 3` is 0.999...), and a MOVE between packed
items carries a sign of F from an unsigned source into a signed receiver.

### What has not been measured

- IBM Enterprise COBOL, and the Fujitsu and Hitachi compilers: neither the
  input they accept nor how the generated COBOL behaves under them.
- EBCDIC. Collating order, and the zone a sign is kept in, are those of an
  ASCII machine.
- Speed, and programs larger than the tests (the longest is 119
  lines).
- GnuCOBOL versions other than 3.2.0, and `-std` settings other than
  `default`.
- The interpreter does not define MOVE of data that is not numeric into a
  numeric item, nor a subscript out of range with no generated check: it
  stops and says so.

## Plans

- **0.2.** First, what real programs cannot do without: COPY, sections
  in the PROCEDURE DIVISION, USAGE COMP and BINARY, CALL and the LINKAGE
  SECTION. Then: procedures with typed arguments and local variables;
  typed module imports in place of COPY; free-format source; a date type;
  a CRYPTO statement switched by policy, with a key-handle type, expanding
  to ICSF and PKCS #11; a unit-test facility.
- **0.3.** A string type that carries its length and character encoding;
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
