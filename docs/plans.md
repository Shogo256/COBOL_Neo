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
  the other intrinsic functions, variable-length records, OCCURS
  DEPENDING ON, de-editing and arithmetic into edited items, ACCESS
  MODE DYNAMIC with START. Literals in hexadecimal notation were the
  first of these, and are read (2026-12-06; not in a release yet).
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
