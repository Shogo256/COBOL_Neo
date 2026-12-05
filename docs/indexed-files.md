<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Indexed files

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
