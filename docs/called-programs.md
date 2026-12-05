<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Called programs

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
EXCEPTION the two part (the twelfth of
[the differences from GnuCOBOL](gnucobol-differences.md)), and the
checks follow the statements of ON EXCEPTION as well.

A name is the PROGRAM-ID letter for letter, as GnuCOBOL takes it. The
IBM compiler, under its default PGMNAME(COMPAT), folds names to upper
case, so `CALL "helper"` reaches HELPER there and nothing under
GnuCOBOL; a literal with small letters gets a note, `NEO-GNUCOBOL`.

**The reference interpreter** runs a CALL when it is given the called
programs (`cobneo run MAIN.cbl SUB.cbl ...`). A called program keeps its
storage and its open files from one CALL to the next, until CANCEL;
RETURN-CODE is one for the whole run (see
[The COBOL it reads](reading.md)); STOP RUN in any program ends the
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
