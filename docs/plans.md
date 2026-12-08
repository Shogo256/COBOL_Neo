<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Plans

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
  the other intrinsic functions, de-editing and arithmetic into edited
  items, ACCESS MODE DYNAMIC with START. Read already (2026-12-06 to
  2026-12-08; in no release yet): literals in hexadecimal notation,
  OCCURS DEPENDING ON for a table that is the last of its record,
  LENGTH OF in a MOVE, and a sequential file of records of varying
  length, written and read (under IBM's default VLR(STANDARD)). With these, 11 of the 19
  batch programs of CardDemo are read; the other eight stop at IMS,
  SQL, a RECORD KEY outside its record and a copybook with tabs, and
  none of them at an intrinsic function (the 19 use the two that are
  read, and no other).
  Then what was planned
  for 1.1 and not done there, since 1.1 went to reading more of
  existing COBOL: procedures with typed arguments and local variables;
  typed module imports in place of COPY; free-format source; a date
  type; a CRYPTO statement switched by policy, with a key-handle type,
  expanding to ICSF and PKCS #11; a unit-test facility.
- **1.3.** A string type that carries its length and character encoding;
  typing of EXEC SQL and EXEC CICS.
- **After that.** Verification of the output for IBM Enterprise COBOL;
  reading the Fujitsu and Hitachi dialects.
