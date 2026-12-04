      * SPDX-License-Identifier: AGPL-3.0-only
      * MOVE between every kind of item: decimal points line up,
      * alphanumeric data is padded or cut on the right, groups move as
      * characters, and a redefinition shows the same bytes another way.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. MOVES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  N5V2                PIC 9(5)V99 VALUE 12345.67.
       01  S3V1                PIC S9(3)V9 VALUE -123.4.
       01  P7                  PIC S9(7) COMP-3 VALUE -7654321.
       01  PU                  PIC 9(3)V99 COMP-3 VALUE 123.45.
       01  X10                 PIC X(10) VALUE "ABCDEFGHIJ".
       01  X3                  PIC X(3) VALUE "007".
       01  DIGITS-X            PIC X(5) VALUE "00042".
       01  G1.
           05  G1-A            PIC X(3) VALUE "ONE".
           05  G1-N            PIC 9(3) VALUE 123.
           05  G1-P            PIC S9(3) COMP-3 VALUE -45.
       01  G2.
           05  G2-A            PIC X(4).
           05  G2-B            PIC X(6).
       01  VIEW.
           05  V-NUM           PIC S9(5) VALUE -12345.
           05  V-CHARS REDEFINES V-NUM PIC X(5).
           05  V-PARTS REDEFINES V-NUM.
               10  V-HIGH      PIC 9(2).
               10  V-LOW       PIC 9(3).
       01  FLAGS.
           05  COLOUR          PIC X VALUE "R".
               88  IS-RED      VALUE "R".
               88  IS-GREEN    VALUE "G".
               88  IS-WARM     VALUE "R" "O" "Y".
           05  GRADE           PIC 9(2) VALUE 55.
               88  PASSED      VALUE 50 THRU 99.
               88  TOP-GRADE   VALUE 90 THRU 99.
       01  R-N3                PIC 9(3).
       01  R-N3V3              PIC 9(3)V9(3).
       01  R-S5                PIC S9(5).
       01  R-P5V2              PIC S9(5)V99 COMP-3.
       01  R-X4                PIC X(4).
       01  R-X12               PIC X(12).
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE N5V2 TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM 12345.67  " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE S3V1 TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM -123.4    " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE P7 TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM -7654321  " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE PU TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM 123.45    " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE 7 TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM 7         " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE -0.5 TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM -0.5      " R-N3 " " R-N3V3 " " R-P5V2
           MOVE ZERO TO R-N3 R-N3V3 R-S5 R-P5V2
           DISPLAY "FROM ZERO      " R-N3 " " R-N3V3 " " R-S5 " "
               R-P5V2
           MOVE X10 TO R-X4 R-X12
           DISPLAY "X10            [" R-X4 "] [" R-X12 "]"
           MOVE "AB" TO R-X4 R-X12
           DISPLAY "LITERAL        [" R-X4 "] [" R-X12 "]"
           MOVE SPACES TO R-X4
           MOVE ALL "-=" TO R-X12
           DISPLAY "FIGURATIVE     [" R-X4 "] [" R-X12 "]"
           MOVE ZEROS TO R-X4
           MOVE QUOTE TO R-X12
           DISPLAY "ZEROS QUOTE    [" R-X4 "] [" R-X12 "]"
           MOVE G1 TO G2
           DISPLAY "GROUP TO GROUP [" G2-A "] [" G2-B "]"
           MOVE "ZZZZZZZZZZ" TO G2
           MOVE G1-A TO G2
           DISPLAY "ITEM TO GROUP  [" G2-A "] [" G2-B "]"
           MOVE G1 TO R-X12
           MOVE X10 TO G2
           DISPLAY "X TO GROUP     [" G2-A "] [" G2-B "]"
           MOVE X3 TO R-N3
           MOVE DIGITS-X TO R-S5
           DISPLAY "DIGITS IN X    " R-N3 " " R-S5
           MOVE G1-N TO R-X4
           DISPLAY "NUMBER TO X    [" R-X4 "]"
           MOVE 123 TO V-NUM
           DISPLAY "REDEFINED      [" V-CHARS "] " V-HIGH " " V-LOW
           MOVE "54321" TO V-CHARS
           DISPLAY "THROUGH X      " V-NUM
           MOVE 9 TO V-HIGH
           MOVE 8 TO V-LOW
           DISPLAY "THROUGH PARTS  " V-NUM
           IF IS-RED AND IS-WARM AND NOT IS-GREEN
               DISPLAY "RED IS WARM"
           END-IF
           SET IS-GREEN TO TRUE
           IF IS-GREEN AND NOT IS-WARM DISPLAY "GREEN NOW" END-IF
           IF PASSED AND NOT TOP-GRADE DISPLAY "PASSED" END-IF
           SET TOP-GRADE TO TRUE
           DISPLAY "GRADE          " GRADE
           STOP RUN.
