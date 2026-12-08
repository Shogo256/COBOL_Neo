<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Real programs

The programs of AWS CardDemo
(github.com/aws-samples/aws-mainframe-modernization-carddemo, at commit
59cc6c2 of 2025-10-16, Apache-2.0), a credit card application written
for the mainframe, were given to `cobneo` as they are, with their
copybooks. It has 44 programs, 30,175 lines. This is a count, not a
test in this repository: the programs are not copied here.

- 25 use EXEC CICS, and stop at the first COPY of a copybook that CICS
  supplies and CardDemo does not (DFHAID, DFHBMSCA) or at the EXEC.
- Of the 19 batch programs, **11 are read, checked and translated**,
  and GnuCOBOL accepts the translation (`cobc -fsyntax-only`, no
  message): CBACT01C, CBACT02C, CBACT03C, CBACT04C, CBCUS01C, CBSTM03B,
  CBTRN01C, CBTRN02C, CBTRN03C, COBSWAIT and CSUTLDTC, 3,918 lines.
  They were not run: nine read VSAM data sets, which neither GnuCOBOL
  nor the reference interpreter reads, and the other two call routines
  of the mainframe (MVSWAIT, CEEDAYS). (CSUTLDTC and CBACT01C are read
  since 2026-12-06, and by no release yet: 1.1.1 reads nine.)
- The other 8 stop at: USAGE COMP-5 (3; they are IMS programs, and
  the ENTRY statement and the calls of DL/I come next), a RECORD KEY
  that is not an item of the record of its file but of WORKING-STORAGE
  (2; the Language Reference has that the key "must be described within
  a record description entry associated with the file", so these are
  refused, not unread), EXEC DLI and EXEC SQL (2), and a copybook
  whose lines begin with tab characters, which take its text past
  column 72 (1; GnuCOBOL refuses it as well).
  Each is the first thing that stops the program, not all that would.

Six of the eleven were added by reading one to three things each:
FUNCTION CURRENT-DATE in a MOVE (CBTRN02C), reference modification with
an item for the length (CBSTM03B), ALTERNATE RECORD KEY with STRING
(CBACT04C), numeric-edited items with NEXT SENTENCE and FUNCTION MOD
(CBTRN03C), literals in hexadecimal notation with OCCURS DEPENDING ON
and LENGTH OF in a MOVE (CSUTLDTC), and a file of records of varying
length that is written (CBACT01C). An earlier count here gave "a RECORD KEY that is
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

CSUTLDTC (3, and one note) is there to call CEEDAYS, a service of IBM
Language Environment, with a date and its format as strings that carry
their length: a binary length and a table of characters DEPENDING ON
it. The checks report its PERFORM ... THRU (NEO2) and two binary
numbers that can be negative moved to items with no sign (NEO1). Where
it sets the lengths by MOVE LENGTH OF, the checks know them and add
nothing; after the CALL, which may have changed a length, a check is
written before the record is moved. Its level-88 names are on a group,
and their values are the tokens CEEDAYS hands back, eight bytes each
in hexadecimal (`X'000309CB59C3C5C5'`), of which the last three are
the characters CEE in EBCDIC (by the tables of iconv for IBM-037 and
IBM-1047). One thing is read off the program, and is no finding of
the checks: `MOVE WS-DATE-TO-TEST TO WS-DATE` moves the record, which
begins with the two bytes of its length, into ten characters, so the
message shows those two bytes and eight characters of the date.

CBACT01C (2, and one note) reads the account file and writes three
files from it, one of them of records of varying length, 10 to 80
characters. NEO5 reports the WRITE of its first output record, and it
is a way the program can go: one field of that record, a packed
number, is stored into only `IF` the amount read is zero (`MOVE
2525.00`), so for any other account it goes to the file as the record
before left it, or as nothing left it. NEO1 reports the binary number
of four digits moved to one of three, as in four programs before. The
lengths of its varying records are numbers written out (12 and 39), so
the checks know them and no note stands at those WRITEs.

Before these programs were looked at, none was read: what they needed
beyond COPY, sections, binary items and CALL was found by counting what
stopped them, and indexed files, ACCEPT, INITIALIZE, reference
modification and a FILE STATUS in a group were added for it.
