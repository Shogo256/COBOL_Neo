      * SPDX-License-Identifier: AGPL-3.0-only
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
