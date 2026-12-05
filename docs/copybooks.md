<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Copybooks

**Where they are looked for.** In the directory of the source, then in
each directory given with `-I`, in that order. The name is tried as
written, in upper case and in lower case, alone and with `.cpy`, `.cbl`
and `.cob` in either case; a name given as a literal is a file name.
With `OF library` (or `IN`), the library is a directory of that name
inside those directories. This is how a copybook is found on a file
system; it is not how z/OS finds a member of a library (by the first
eight characters of its name, in the data sets of SYSLIB), and a name
that two members share after eight characters is two files here.

**A copybook that is not found is an error**, at the line of its COPY,
for every command. No COPY is passed over: a program is not checked,
translated or listed with a part of it unread.

**Lines.** A finding in a copybook names the copybook and the line
there, and the line of the source whose COPY brought it in:

```text
books/SHOW.cpy:2: warning[NEO1]: the sum can reach 100, but COUNTER (PIC 9(2)) holds 2 integer digits: the high-order digits are dropped without notice
    copied by main.cbl:13
    fix: widen COUNTER, or add ON SIZE ERROR, or write TRUNCATED after COUNTER to drop the digits on purpose
```

The lines of the source after a COPY keep their own numbers. So do
syntax errors and refusals inside a copybook, the source map, and the
messages that name a line (`source line 2 of books/SHOW.cpy`). Text that
REPLACING put in is on the line of the first word it replaced.

**The rules** are those of IBM's *Enterprise COBOL for z/OS 6.4 Language
Reference*, "COPY statement" and "Comparison and replacement rules", as
published at ibm.com/docs and read on 2026-12-05. Where COBOL Neo does
less: LEADING and TRAILING are refused; debugging lines are refused, in
copybooks as elsewhere; comments in a copybook are all carried over,
those inside text that was replaced too (the compiler drops those); and
the word COPY in a comment paragraph of the IDENTIFICATION DIVISION
(AUTHOR and the like) is taken for a COPY statement, where the compiler
takes it for part of the comment.
