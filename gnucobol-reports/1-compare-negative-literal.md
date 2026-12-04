<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Filed on 2026-12-05 as https://sourceforge.net/p/gnucobol/bugs/1310/ (milestone: GC 3.2)

The text as drafted; what was filed differs in a few words.

## Title

Constant folding: numeric field compared with a negative literal of more integer digits gives the opposite result

## Body

A numeric DISPLAY field compared by `<`, `<=`, `>` or `>=` with a **negative** numeric literal that has more integer digits than the field is folded at compile time to the wrong constant. `cobc` also prints a warning that states the wrong result.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, -std=default

The code in question reads the same in the 3.2 release, in branches/gnucobol-3.x and in trunk (read on 2026-12-05); I have only built and run 3.2.0.

### Program

           IDENTIFICATION DIVISION.
           PROGRAM-ID. CMPNEG.
           DATA DIVISION.
           WORKING-STORAGE SECTION.
           01  U PIC 9(2) VALUE 6.
           01  S PIC S9(2) VALUE -6.
               88  S-LOW VALUE -250 THRU -1.
           01  P PIC S9(2) COMP-3 VALUE -6.
           PROCEDURE DIVISION.
               IF U > -250 DISPLAY "1: U > -250 TRUE"
               ELSE DISPLAY "1: U > -250 FALSE" END-IF.
               IF U < -250 DISPLAY "2: U < -250 TRUE"
               ELSE DISPLAY "2: U < -250 FALSE" END-IF.
               IF S >= -100 DISPLAY "3: S >= -100 TRUE"
               ELSE DISPLAY "3: S >= -100 FALSE" END-IF.
               IF S > -99 DISPLAY "4: S > -99 TRUE"
               ELSE DISPLAY "4: S > -99 FALSE" END-IF.
               IF P > -250 DISPLAY "5: P > -250 TRUE"
               ELSE DISPLAY "5: P > -250 FALSE" END-IF.
               IF S + 0 > -250 DISPLAY "6: S + 0 > -250 TRUE"
               ELSE DISPLAY "6: S + 0 > -250 FALSE" END-IF.
               IF S-LOW DISPLAY "7: S-LOW TRUE"
               ELSE DISPLAY "7: S-LOW FALSE" END-IF.
               EVALUATE S
                   WHEN -250 THRU -1 DISPLAY "8: WHEN -250 THRU -1"
                   WHEN OTHER DISPLAY "8: WHEN OTHER"
               END-EVALUATE.
               STOP RUN.

### Result with `cobc -x cmpneg.cob`

    1: U > -250 FALSE
    2: U < -250 TRUE
    3: S >= -100 FALSE
    4: S > -99 TRUE
    5: P > -250 TRUE
    6: S + 0 > -250 TRUE
    7: S-LOW FALSE
    8: WHEN OTHER

and at compile time, for line 1:

    warning: literal '-250' has more digits than 'U' [-Wconstant-expression]
    warning: expression is always FALSE [-Wconstant-expression]

### Expected

    1: U > -250 TRUE
    2: U < -250 FALSE
    3: S >= -100 TRUE
    4: S > -99 TRUE
    5: P > -250 TRUE
    6: S + 0 > -250 TRUE
    7: S-LOW TRUE
    8: WHEN -250 THRU -1

No value of a two-digit field is below -250, so `U > -250` holds for every value and `U < -250` for none. Lines 4, 5 and 6 (a literal that fits, a COMP-3 field, an expression) are right as they are and are there for contrast. Lines 7 and 8 show that the THRU range of a level-88 name and of EVALUATE goes through the same comparison.

With `cobc -x -fno-constant-folding cmpneg.cob` all eight lines are as expected.

An untranslated loop such as `PERFORM UNTIL U > -250` never ends, since the condition is folded to FALSE.

### Where

`compare_field_literal` in cobc/tree.c (line 5592 and after in the 3.2 release). When the literal has more whole digits than the field, the result is folded without looking at the sign of the literal:

    if (category == CB_CATEGORY_NUMERIC) {
        switch (op) {
        case '>':
        case ']':
            return cb_false;
        case '<':
        case '[':
            return cb_true;

That is right for a positive literal and the opposite of right for a negative one. Returning the other constant when `l->sign < 0` would put it right, as far as I can see; the `=` and `~` cases just above do not depend on the sign and are correct.
