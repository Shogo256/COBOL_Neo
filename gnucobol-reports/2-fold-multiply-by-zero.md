<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Filed on 2026-12-05 as https://sourceforge.net/p/gnucobol/bugs/1311/ (milestone: GC 3.2)

The text as drafted; what was filed differs in a few words.

## Title

Constant folding: `expr * 0` is replaced by 0, so a division by zero in `expr` raises no SIZE ERROR

## Body

When the right operand of a multiplication is the literal 0, `cobc` replaces the whole product by the literal 0 at compile time. The left operand is then never evaluated, and a division by zero in it no longer raises the size error condition: ON SIZE ERROR is not taken and the receiving item is set to zero.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, -std=default

The code in question reads the same in the 3.2 release, in branches/gnucobol-3.x and in trunk (read on 2026-12-05); I have only built and run 3.2.0.

### Program

           IDENTIFICATION DIVISION.
           PROGRAM-ID. FOLDZERO.
           DATA DIVISION.
           WORKING-STORAGE SECTION.
           01  A PIC 9(4) VALUE 7.
           01  B PIC 9(4) VALUE 0.
           01  R PIC 9(4) VALUE 1234.
           PROCEDURE DIVISION.
               COMPUTE R = A / B
                   ON SIZE ERROR DISPLAY "1: SIZE ERROR, R = " R
                   NOT ON SIZE ERROR DISPLAY "1: NO SIZE ERROR, R = " R
               END-COMPUTE.
               MOVE 1234 TO R.
               COMPUTE R = (A / B) * 0
                   ON SIZE ERROR DISPLAY "2: SIZE ERROR, R = " R
                   NOT ON SIZE ERROR DISPLAY "2: NO SIZE ERROR, R = " R
               END-COMPUTE.
               MOVE 1234 TO R.
               COMPUTE R = 0 * (A / B)
                   ON SIZE ERROR DISPLAY "3: SIZE ERROR, R = " R
                   NOT ON SIZE ERROR DISPLAY "3: NO SIZE ERROR, R = " R
               END-COMPUTE.
               MOVE 1234 TO R.
               COMPUTE R = (A / B) * B
                   ON SIZE ERROR DISPLAY "4: SIZE ERROR, R = " R
                   NOT ON SIZE ERROR DISPLAY "4: NO SIZE ERROR, R = " R
               END-COMPUTE.
               STOP RUN.

### Result with `cobc -x foldzero.cob`

    1: SIZE ERROR, R = 1234
    2: NO SIZE ERROR, R = 0000
    3: SIZE ERROR, R = 1234
    4: SIZE ERROR, R = 1234

### Expected

    1: SIZE ERROR, R = 1234
    2: SIZE ERROR, R = 1234
    3: SIZE ERROR, R = 1234
    4: SIZE ERROR, R = 1234

A division by zero is a size error wherever it stands in the expression, and with ON SIZE ERROR the receiving item keeps its value. Statement 2 differs from statement 3 only in the order of the factors, and from statement 4 only in that the zero is a literal and not an item holding zero.

With `cobc -x -fno-constant-folding foldzero.cob` all four lines are as expected.

### Where

`cb_build_binary_op` in cobc/tree.c (line 5970 in the 3.2 release), in the branch for a right operand that is a numeric literal:

    if (op == '*'
     && yval == 0) {		/* * ZERO is ZERO */
        return cb_zero_lit;
    }

This drops `x` whatever it is. It is safe when `x` cannot raise a size error (a literal, a single item); when `x` is an expression with a division or an exponentiation in it, the fold changes what the statement does. Folding only when `x` is not itself a binary operation would keep the common case and leave the rest to run time.
