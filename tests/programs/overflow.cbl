      * SPDX-License-Identifier: AGPL-3.0-only
      * Digits that do not fit: dropped without ON SIZE ERROR, kept out
      * with it. Every arithmetic verb, zoned and packed receivers.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. OVERFLOW.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  Z3                  PIC 9(3) VALUE 990.
       01  S3                  PIC S9(3) VALUE -990.
       01  P3                  PIC S9(3) COMP-3 VALUE 990.
       01  U3                  PIC 9(3) COMP-3 VALUE 990.
       01  D2                  PIC S9(2)V9(2) VALUE 99.50.
       01  N                   PIC 9(4) VALUE 1234.
       01  R                   PIC S9(3) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           ADD 15 TO Z3
           ADD -15 TO S3
           ADD 15 5 TO P3
           ADD 15 5 TO U3
           DISPLAY "ADD      " Z3 " " S3 " " P3 " " U3
           MOVE 990 TO Z3 P3 U3
           MOVE -990 TO S3
           ADD 15 TO Z3 ON SIZE ERROR DISPLAY "SIZE Z3" END-ADD
           ADD -15 TO S3 ON SIZE ERROR DISPLAY "SIZE S3" END-ADD
           ADD 15 5 TO P3
               ON SIZE ERROR DISPLAY "SIZE P3"
               NOT ON SIZE ERROR DISPLAY "FITS P3"
           END-ADD
           ADD 5 4 TO U3
               ON SIZE ERROR DISPLAY "SIZE U3"
               NOT ON SIZE ERROR DISPLAY "FITS U3"
           END-ADD
           DISPLAY "ADD KEPT " Z3 " " S3 " " P3 " " U3
           SUBTRACT 20 FROM S3
           SUBTRACT 1000 FROM Z3
           DISPLAY "SUBTRACT " S3 " " Z3
           MOVE 990 TO Z3
           MULTIPLY 12 BY Z3
           MOVE 990 TO P3
           MULTIPLY -12 BY P3
           DISPLAY "MULTIPLY " Z3 " " P3
           MOVE 990 TO Z3
           MULTIPLY 12 BY Z3
               ON SIZE ERROR DISPLAY "SIZE MUL"
           END-MULTIPLY
           DISPLAY "MUL KEPT " Z3
           DIVIDE 0.001 INTO Z3
           DISPLAY "DIVIDE   " Z3
           MOVE 990 TO Z3
           DIVIDE 0.001 INTO Z3
               ON SIZE ERROR DISPLAY "SIZE DIV"
           END-DIVIDE
           DISPLAY "DIV KEPT " Z3
           COMPUTE Z3 = N * 3
           COMPUTE S3 = N * -3
           COMPUTE P3 = N * N
           COMPUTE U3 = 0 - N
           DISPLAY "COMPUTE  " Z3 " " S3 " " P3 " " U3
           COMPUTE D2 = N / 8
           DISPLAY "FRACTION " D2
           COMPUTE D2 ROUNDED = 99.995
           DISPLAY "CARRY    " D2
           COMPUTE D2 ROUNDED = 99.995
               ON SIZE ERROR DISPLAY "SIZE CARRY"
           END-COMPUTE
           MOVE N TO Z3
           MOVE N TO S3
           MOVE -1234 TO S3
           MOVE 12345.678 TO D2
           DISPLAY "MOVE     " Z3 " " S3 " " D2
           MOVE 7 TO R
           ADD N TO Z3 GIVING R
           DISPLAY "GIVING   " R
           COMPUTE R Z3 S3 = N + N
               ON SIZE ERROR DISPLAY "SIZE SEVERAL"
           END-COMPUTE
           DISPLAY "SEVERAL  " R " " Z3 " " S3
           STOP RUN.
