<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Not filed. Drafted on 2026-12-05.

## Title

ADD/SUBTRACT into COMP-3: ROUNDED MODE IS NEAREST-EVEN rounds a half away from zero

## Body

When ADD or SUBTRACT (without GIVING) has one operand, or literals only, and the receiving item is COMP-3, `ROUNDED MODE IS NEAREST-EVEN` rounds an exact half away from zero instead of to the even digit: 0.25 becomes 0.3 in an item with one decimal place, and 0.45 becomes 0.5. Results that are not an exact half are rounded rightly, and so is a half whose even neighbour is the one away from zero (0.35 becomes 0.4).

This looks like a relative of bug #934 ("BCD ADD/SUBTRACT does not apply default ROUNDED mode"): the same statements, the same kind of receiving item. There the default mode was not applied; here a mode that is written out is taken for NEAREST-AWAY-FROM-ZERO.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, -std=default

I have only built and run 3.2.0, and have not checked whether the change made for #934 in the development branch covers this.

### Program

           IDENTIFICATION DIVISION.
           PROGRAM-ID. ROUNDEVEN.
           DATA DIVISION.
           WORKING-STORAGE SECTION.
           01  P PIC S9V9 COMP-3.
           01  Z PIC S9V9.
           01  X PIC S9V99 COMP-3 VALUE 0.25.
           PROCEDURE DIVISION.
               MOVE 0.5 TO P.
               SUBTRACT 0.25 FROM P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "1: SUBTRACT 0.25 FROM P (COMP-3)   " P.
               MOVE 0.5 TO Z.
               SUBTRACT 0.25 FROM Z ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "2: SUBTRACT 0.25 FROM Z (DISPLAY)  " Z.
               MOVE 0.5 TO P.
               SUBTRACT X FROM P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "3: SUBTRACT X FROM P               " P.
               MOVE 0.5 TO P.
               SUBTRACT X 0.00 FROM P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "4: SUBTRACT X 0.00 FROM P          " P.
               MOVE 0.5 TO P.
               SUBTRACT 0.25 FROM P GIVING P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "5: SUBTRACT 0.25 FROM P GIVING P   " P.
               MOVE 0.5 TO P.
               COMPUTE P ROUNDED MODE IS NEAREST-EVEN = P - 0.25.
               DISPLAY "6: COMPUTE P = P - 0.25            " P.
               MOVE 0.4 TO P.
               ADD 0.05 TO P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "7: ADD 0.05 TO P (0.45)            " P.
               MOVE 0.3 TO P.
               ADD 0.05 TO P ROUNDED MODE IS NEAREST-EVEN.
               DISPLAY "8: ADD 0.05 TO P (0.35)            " P.
               STOP RUN.

### Result with `cobc -x roundeven.cob`

    1: SUBTRACT 0.25 FROM P (COMP-3)   +0.3
    2: SUBTRACT 0.25 FROM Z (DISPLAY)  +0.2
    3: SUBTRACT X FROM P               +0.3
    4: SUBTRACT X 0.00 FROM P          +0.2
    5: SUBTRACT 0.25 FROM P GIVING P   +0.2
    6: COMPUTE P = P - 0.25            +0.2
    7: ADD 0.05 TO P (0.45)            +0.5
    8: ADD 0.05 TO P (0.35)            +0.4

### Expected

    1: SUBTRACT 0.25 FROM P (COMP-3)   +0.2
    2: SUBTRACT 0.25 FROM Z (DISPLAY)  +0.2
    3: SUBTRACT X FROM P               +0.2
    4: SUBTRACT X 0.00 FROM P          +0.2
    5: SUBTRACT 0.25 FROM P GIVING P   +0.2
    6: COMPUTE P = P - 0.25            +0.2
    7: ADD 0.05 TO P (0.45)            +0.4
    8: ADD 0.05 TO P (0.35)            +0.4

0.25 lies halfway between 0.2 and 0.3, and NEAREST-EVEN takes the one whose last digit is even. Lines 2, 4, 5 and 6 are the same subtraction with a DISPLAY receiver, with a second operand, with GIVING and as COMPUTE, and all give 0.2. Lines 1, 3 and 7 are wrong; `-fno-constant-folding` does not change them. The other rounding modes give the expected results in these statements.
