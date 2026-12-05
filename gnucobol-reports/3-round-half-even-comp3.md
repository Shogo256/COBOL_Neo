<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Filed on 2026-12-05 as https://sourceforge.net/p/gnucobol/bugs/1312/ (milestone: GC 3.2)

The text as filed.

## Title

ADD/SUBTRACT into COMP-3: ROUNDED MODE IS NEAREST-EVEN rounds a half away from zero

## Body

When ADD or SUBTRACT (without GIVING) has one operand, or literals only, and the receiving item is COMP-3, `ROUNDED MODE IS NEAREST-EVEN` rounds an exact half away from zero instead of to the even digit: 0.25 becomes 0.3 in an item with one decimal place, and 0.45 becomes 0.5. Results that are not an exact half are rounded rightly, and so is a half whose even neighbour is the one away from zero (0.35 becomes 0.4).

This is in the same code as bug #934 ("BCD ADD/SUBTRACT does not apply default ROUNDED mode"), `cob_add_bcd`, but it is another fault, and the change made for #934 (r5289) does not touch it. There the default mode was not applied; here a mode that is written out is carried out as NEAREST-AWAY-FROM-ZERO.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, -std=default

I have only built and run 3.2.0. The code in question reads the same in the 3.2 release, in branches/gnucobol-3.x and in trunk (read at r5794 on 2026-12-05).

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

### Where

`cob_add_bcd` in libcob/numeric.c (line 3099 in the 3.2 release, 3191 in branches/gnucobol-3.x, 3065 in trunk), where it decides which rounding modes need to know whether the digits being dropped are exactly a half:

    /* for all those rounding options we need we need a check for
       the result being exactly between the two nearest values */
    if (opt
      & ( COB_STORE_AWAY_FROM_ZERO | COB_STORE_PROHIBITED
        | COB_STORE_TOWARD_GREATER | COB_STORE_TOWARD_LESSER
        | COB_STORE_NEAR_TOWARD_ZERO)) {
        check_all_zeros = 1;
        all_zeros = 1;
    }

`COB_STORE_NEAR_EVEN` is not in the list, so `all_zeros` stays 0 for it. `handle_bcd_rounding` does have a case for NEAR_EVEN, but its test for a half depends on that flag (line 2861 in 3.2, and the same at line 2907):

    case COB_STORE_NEAR_EVEN:
        if (all_zeros && (round & 0x0F) == 0x05) {
            if (round & 0x10) {
                *byte += 5;
            }
        } else {
            *byte += 5;
        }
        break;

With `all_zeros` 0 the first branch is never taken, and what is left is the `*byte += 5` of NEAREST-AWAY-FROM-ZERO. Adding `COB_STORE_NEAR_EVEN` to the list in `cob_add_bcd` looks like the fix; I have not built it.
