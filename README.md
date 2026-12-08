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

This is version 1.1.1, with what has been read since and is in no
release yet, the first steps of 1.2: literals in hexadecimal notation,
OCCURS DEPENDING ON, LENGTH OF in a MOVE, and files of records of
varying length. It covers a part of COBOL, and that
part is still narrower than most COBOL in use: of the 19 batch
programs of one public application, it reads eleven
([Real programs](docs/real-programs.md); 1.1.1 reads nine).
Anything outside it is refused with its line, never passed through
unread.
It has been verified with GnuCOBOL 3.2 only. **It has not been run against
IBM Enterprise COBOL, nor against the Fujitsu or Hitachi compilers.**

This page is a summary. The whole of it is in the documents under
[docs/](docs/), listed [below](#documents); what each version changed is
in the [release notes](https://github.com/Shogo256/COBOL_Neo/releases).
The same repository is on
[SourceForge](https://sourceforge.net/projects/cobol-neo/).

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
--keep-gnucobol-behaviour              (check, build, run) see
                                       docs/writing.md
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

| Check | What it reports |
|---|---|
| NEO1, silent truncation | a store that can lose integer digits, fraction digits or a sign; a divisor that can be zero with no ON SIZE ERROR; a STRING that may not fit its receiver |
| NEO2, control flow | GO TO, ALTER, NEXT SENTENCE and PERFORM ... THRU; a PERFORM that leads back into a paragraph still being performed |
| NEO3, unvalidated input | an item of an `UNTRUSTED` record used before `VALIDATE` has passed it |
| NEO4, discriminated REDEFINES | a view of storage read outside an IF or EVALUATE that tests its discriminator |
| NEO5, uninitialised read | an item read on some path before anything was stored into it; a record used where its READ is not known to have found one |
| NEO6, unchecked FILE STATUS | a status not looked at before the next statement sets it again, or the program ends |
| NEO7, subscript range | a subscript always outside its table; one that cannot be decided gets a check in the COBOL that is written, which stops the run rather than leave the table; the same for the start and the length of a reference modification |
| NEO8, mismatched MOVE | characters moved to a numeric item, or a number moved to characters |

What each takes into account, and what excuses a finding, is in
[docs/checks.md](docs/checks.md).

## What it reads

Fixed-format COBOL in the IBM Enterprise COBOL dialect, one program in a
file:

- COPY with REPLACING; paragraphs and sections; CALL with the LINKAGE
  SECTION.
- Levels 01 to 49, 77 and 88; PIC 9, S, V and X up to 18 digits, and
  numeric-edited PICTUREs; USAGE DISPLAY, COMP-3 and BINARY; OCCURS n
  TIMES, REDEFINES, VALUE.
- Alphanumeric literals in hexadecimal notation (`X"C1C2"`), wherever
  an alphanumeric literal may stand.
- OCCURS DEPENDING ON, for a table that is the last item of its
  record, with the groups above it as long as its object makes them;
  LENGTH OF, in a MOVE to a numeric item.
- Sequential, line sequential and indexed files, the last with
  alternate keys that have no duplicates; a sequential file of records
  of varying length (RECORD IS VARYING ... DEPENDING ON), written and
  read, a READ of a record shorter than its description giving "04"
  as under IBM's default VLR(STANDARD).
- MOVE, COMPUTE, ADD, SUBTRACT, MULTIPLY, DIVIDE, IF, EVALUATE, PERFORM,
  GO TO, OPEN, READ, WRITE, REWRITE, DELETE, CLOSE, DISPLAY, ACCEPT,
  INITIALIZE, STRING, CALL, STOP RUN and GOBACK; reference
  modification; FUNCTION CURRENT-DATE in a MOVE, and FUNCTION MOD.
- COBOL Neo's own words: `NEO`, `UNTRUSTED`, `RANGE`, `VALIDATE`,
  `DISCRIMINATED BY` and `TRUNCATED`.

Not read, among others: UNSTRING, INSPECT, SEARCH, SORT, the other
intrinsic functions, REWRITE of records of varying length, items that
follow a table of OCCURS DEPENDING ON, EXEC SQL and EXEC CICS.

[docs/reading.md](docs/reading.md) has every statement with what of it is
read, and the list of what is not. Three things have a document of their
own: [copybooks](docs/copybooks.md), [indexed files](docs/indexed-files.md)
and [called programs](docs/called-programs.md).

## What it writes

Plain fixed-format COBOL: the original names, level numbers and comments,
no COPY and no library, and a source map beside it. A check that could
not be made while reading becomes an IF with DISPLAY, MOVE 16 TO
RETURN-CODE and STOP RUN. Some places where GnuCOBOL 3.2 does otherwise
than COBOL says are written so that it does not, or get a note,
`NEO-GNUCOBOL`; all that are known are
[listed](docs/gnucobol-differences.md). See
[docs/writing.md](docs/writing.md).

A literal in hexadecimal notation is written as it stands, and its bytes
are the same wherever it runs: for every byte from 00 to FF, the
reference interpreter and GnuCOBOL 3.2 display, compare and write to a
file the same (measured). The characters those bytes are, are not the
same. On z/OS they are EBCDIC, where `X'F0'` is the digit 0 (by the
tables of iconv; not run on z/OS); on the ASCII machine GnuCOBOL runs on
here, `X"F0"` is no digit and "0" is `X"30"`. So a literal written in
hexadecimal for characters will not match character data as it did on
z/OS, and one written for bytes that are no characters is unchanged.
COBOL Neo changes neither and gives no note: GnuCOBOL does here what
COBOL says, on another machine.

`cobneo cbom` lists the ICSF callable services a source names, as a
CycloneDX 1.6 cryptography bill of materials. COBOL Neo implements no
cryptography. See [docs/cbom.md](docs/cbom.md).

## Verification

Measured on 2026-12-06 on Linux x86-64 with GnuCOBOL 3.2.0: `cargo test`
runs 317 tests, and all pass. Without GnuCOBOL on the path (and
cyclonedx-cli, for one test) the tests that need them fail; they do not
skip. Both are in `shell.nix`.

- **Against GnuCOBOL.** A program run in the reference interpreter and
  its translation run under GnuCOBOL must display the same, leave the
  same files and exit the same: written programs, and generated ones.
  ([docs/verification.md](docs/verification.md))
- **Stress tests**, at three strengths. At the strongest, 400,000
  damaged sources each get a translation or an error with a line, and
  none a panic; and in 50,000 generated programs run with a monitor,
  what a run was seen to do (digits dropped, storage read before it was
  set, a FILE STATUS left unread, an unvalidated item used) had every
  time been reported by the check for it. That shows the checks did
  not miss what these runs did; it does not show they miss nothing.
  ([docs/stress-tests.md](docs/stress-tests.md))
- **Real programs.** Of the 19 batch programs of AWS CardDemo, eleven
  are read, checked and translated, 3,918 lines, and GnuCOBOL accepts
  the translations. They were not run.
  ([docs/real-programs.md](docs/real-programs.md))
- **GnuCOBOL 3.2 and the reference interpreter differ** in twenty-four
  places that are known. Each is listed, with what COBOL Neo does about
  it; five have been reported to GnuCOBOL (see below).
  ([docs/gnucobol-differences.md](docs/gnucobol-differences.md))
- **Not measured:** IBM Enterprise COBOL and the Fujitsu and Hitachi
  compilers; EBCDIC; programs written by hand that are larger than 767
  lines; GnuCOBOL versions other than 3.2.0. The whole list is at the
  end of [docs/verification.md](docs/verification.md).

## Reported to GnuCOBOL

Five of the differences have been reported as bugs of GnuCOBOL, each
with a program that shows it and the place in GnuCOBOL's source it
comes from. The reports and the programs are under
[gnucobol-reports/](gnucobol-reports/).

| Ticket | What GnuCOBOL 3.2 does | On 2026-12-06 |
|---|---|---|
| [#1310](https://sourceforge.net/p/gnucobol/bugs/1310/) | answers the wrong way round when a zoned item is compared by <, <=, > or >= with a negative literal of more integer digits than it has | open |
| [#1311](https://sourceforge.net/p/gnucobol/bugs/1311/) | works out a product with the literal 0 when it compiles, so that a division by zero in the other factor raises no size error | open |
| [#1312](https://sourceforge.net/p/gnucobol/bugs/1312/) | rounds a half away from zero in ADD or SUBTRACT of one operand into a COMP-3 item with ROUNDED MODE IS NEAREST-EVEN | open, with two comments by others |
| [#1314](https://sourceforge.net/p/gnucobol/bugs/1314/) | with its handler for Berkeley DB, carries out a REWRITE in sequential access after the prime key was changed: status 00, and the record is put under the new key | open |
| [#1315](https://sourceforge.net/p/gnucobol/bugs/1315/) | writes a 0 or a / inside a string of Z or * of an edited PICTURE where zeros are suppressed | open |

One more difference was GnuCOBOL's bug #934 before COBOL Neo met it,
and is put right in GnuCOBOL's development branch, though not in 3.2.

## Documents

| Document | What is in it |
|---|---|
| [docs/checks.md](docs/checks.md) | the eight checks: what each reports, and what excuses a finding |
| [docs/reading.md](docs/reading.md) | the COBOL it reads, statement by statement, and what it does not read |
| [docs/copybooks.md](docs/copybooks.md) | where copybooks are looked for, and how their lines are named |
| [docs/indexed-files.md](docs/indexed-files.md) | indexed files: the statements, and the status each leaves |
| [docs/called-programs.md](docs/called-programs.md) | what the checks take a CALL to do, and how a CALL is run |
| [docs/writing.md](docs/writing.md) | the COBOL it writes, and where that is not the source as it stands |
| [docs/cbom.md](docs/cbom.md) | the inventory of calls to ICSF cryptography |
| [docs/verification.md](docs/verification.md) | the tests, suite by suite; three systems written in COBOL Neo; what has not been measured |
| [docs/stress-tests.md](docs/stress-tests.md) | the stress tests, what they found and what they did not |
| [docs/real-programs.md](docs/real-programs.md) | the programs of AWS CardDemo, and what the checks report on them |
| [docs/gnucobol-differences.md](docs/gnucobol-differences.md) | the twenty-four places where GnuCOBOL 3.2 and the reference interpreter differ |
| [docs/plans.md](docs/plans.md) | what is planned, and what is to be proved with a solver |

## Plans

For 1.2: first what real programs show is still missing (the other
intrinsic functions; literals in hexadecimal notation, OCCURS DEPENDING
ON, LENGTH OF and files of records of varying length are read already),
then procedures with typed arguments, typed
imports in place of COPY, free-format source, a date type, a CRYPTO
statement and a unit-test facility. Later: a string type, typing of
EXEC SQL and EXEC CICS, and verification of the output for IBM
Enterprise COBOL. See [docs/plans.md](docs/plans.md).

## License

COBOL Neo is available under the GNU Affero General Public License,
version 3 only, with an exception that leaves the files `cobneo` generates
under terms of your choice, or under a commercial license from Shogo Toda
(Ackermann Computing). See [LICENSE](LICENSE), [NOTICE](NOTICE),
[COMMERCIAL.md](COMMERCIAL.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

Copyright 2026 Shogo Toda (Ackermann Computing).
