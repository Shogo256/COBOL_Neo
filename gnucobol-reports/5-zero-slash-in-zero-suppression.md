<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Filed on 2026-12-06 (2026-12-05, 21:10 UTC) as https://sourceforge.net/p/gnucobol/bugs/1315/ (milestone: GC 3.2)

The text as filed.

## Title

MOVE to numeric-edited: a 0 or / inside a Z or * string is written where zeros are suppressed

## Body

A `0` or a `/` that stands inside a string of Z or * in a numeric-edited PICTURE is always written, also in the part of the item where leading zeros are being suppressed: 123 moved to `PIC ZZ/ZZ/ZZ` gives `  / 1/23`, not `    1/23`. A comma or a B in the same place gives way, as it should. In 3.2.0 the same happens inside a floating string (`--/--9`, `$$0$$9`).

This is the neighbour of bug #1278 (a comma to the left of every digit position is replaced, where it should stay): the same routine and the same rule, the other way round.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, -std=default

I have only built and run 3.2.0. For branches/gnucobol-3.x and trunk I have read the code (at r5794, on 2026-12-06) and not built it; what I expect of them is under "Where".

### Program

           IDENTIFICATION DIVISION.
           PROGRAM-ID. ZEROSLASH.
           DATA DIVISION.
           WORKING-STORAGE SECTION.
           01  E1 PIC ZZ/ZZ/ZZ.
           01  E2 PIC ZZ0ZZ9.
           01  E3 PIC **/**9.
           01  E4 PIC ZZ,ZZ9.
           01  E5 PIC ZZBZZ9.
           01  E6 PIC --/--9.
           01  E7 PIC $$0$$9.
           PROCEDURE DIVISION.
               MOVE 123 TO E1 E2 E3 E4 E5 E6 E7.
               DISPLAY "1: ZZ/ZZ/ZZ  123     [" E1 "]".
               DISPLAY "2: ZZ0ZZ9    123     [" E2 "]".
               DISPLAY "3: **/**9    123     [" E3 "]".
               DISPLAY "4: ZZ,ZZ9    123     [" E4 "]".
               DISPLAY "5: ZZBZZ9    123     [" E5 "]".
               DISPLAY "6: --/--9    123     [" E6 "]".
               DISPLAY "7: $$0$$9    123     [" E7 "]".
               MOVE 123456 TO E1.
               MOVE 12345 TO E2.
               DISPLAY "8: ZZ/ZZ/ZZ  123456  [" E1 "]".
               DISPLAY "9: ZZ0ZZ9    12345   [" E2 "]".
               STOP RUN.

### Result with `cobc -x zero-slash.cob`

    1: ZZ/ZZ/ZZ  123     [  / 1/23]
    2: ZZ0ZZ9    123     [  0123]
    3: **/**9    123     [**/123]
    4: ZZ,ZZ9    123     [   123]
    5: ZZBZZ9    123     [   123]
    6: --/--9    123     [  /123]
    7: $$0$$9    123     [ $0123]
    8: ZZ/ZZ/ZZ  123456  [12/34/56]
    9: ZZ0ZZ9    12345   [120345]

### Expected

    1: ZZ/ZZ/ZZ  123     [    1/23]
    2: ZZ0ZZ9    123     [   123]
    3: **/**9    123     [***123]
    4: ZZ,ZZ9    123     [   123]
    5: ZZBZZ9    123     [   123]
    6: --/--9    123     [   123]
    7: $$0$$9    123     [  $123]
    8: ZZ/ZZ/ZZ  123456  [12/34/56]
    9: ZZ0ZZ9    12345   [120345]

The simple insertion symbols B, 0, / and the comma that stand inside a zero-suppression string or a floating string, or directly to its right, belong to the string: IBM's Enterprise COBOL Language Reference has them "considered part of the string" ("Zero suppression and replacement editing", and the same under "Floating insertion editing"), and #1278 quotes the rule of the standard to the same effect. So while the number has not begun they give way like the Z, the * or the floating character around them. Lines 4 and 5 show GnuCOBOL doing that for the comma and the B. Lines 8 and 9, where the number reaches them, are right as they are.

### Where

In the 3.2 release, `cob_move_display_to_edited` in libcob/move.c (line 878). The comma and the B look at `suppress_zero` (lines 1014 to 1026 and 1038 to 1045); the 0 and the / do not (lines 1033 to 1036):

    case '0':
    case '/':
        *dst = c;
        break;

In branches/gnucobol-3.x the routine is `optimized_move_display_to_edited` (line 979), and there (lines 1230 to 1243; in trunk the same at lines 1237 to 1250):

    case '0':
    case '/':
        if (suppress_zero && prev_float_char) {
            *dst = *prev_float_char;
            *prev_float_char = pad;
            prev_float_char = dst;
            if (*dst != currency) {
                sign_position = dst;
            }
        } else {
            *dst = c;
        }
        dst++;
        break;

So with a floating string the 0 and the / now give way, and lines 6 and 7 of the program should come out right there. With Z or * there is no `prev_float_char`, and the character is still written while `suppress_zero` is set: lines 1 to 3 should be as in 3.2.0. I have read this and not run it.

Writing `pad` in that case, when zeros are still suppressed and a Z or * has been met to the left (the condition that the patch attached to #1278 gives the comma), looks like the fix; I have not built it.
