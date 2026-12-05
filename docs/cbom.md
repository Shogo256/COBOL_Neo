<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Cryptography: an inventory

`cobneo cbom` lists the ICSF callable services a source names: in
`CALL 'CSNBSAE'`, and in other literals (how a dynamic CALL gets its
target). It writes a CycloneDX 1.6 cryptography bill of materials: a
`cryptographic-asset` for each service, with the file and line of each
occurrence. It reads tokens only, so it works on programs the translator
refuses. It carries out COPY first, and
lists a name found in a copybook at the copybook and its line, once
however many sources copy it. A copybook that is not found is an error
here too: a list that leaves part of a program unread would look
complete and not be.

**The names.** The table of services ([src/cbom.rs](../src/cbom.rs)) is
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
expansion to ICSF and PKCS #11 are planned for 1.2.
