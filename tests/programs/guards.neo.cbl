      * SPDX-License-Identifier: AGPL-3.0-only
      * Subscripts that cannot be decided when the program is read get
      * a range check in the COBOL. Here every subscript stays inside.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. GUARDED IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  T.
           05  E               PIC 9(3) OCCURS 10 TIMES VALUE 0.
       01  M.
           05  ROW OCCURS 3 TIMES.
               10  CELL        PIC X OCCURS 3 TIMES VALUE ".".
       01  K                   PIC 9(4) VALUE 7.
       01  L                   PIC S9(2) VALUE 2.
       01  SEED                PIC 9(4) VALUE 1.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 111 TO E(K)
           ADD 1 TO E(K + 3) ON SIZE ERROR CONTINUE END-ADD
           MOVE "X" TO CELL(L, L + 1)
           PERFORM 6 TIMES
               COMPUTE SEED TRUNCATED = (SEED * 7 + 3) / 10
               COMPUTE K TRUNCATED = SEED - SEED / 10 * 10 + 1
               ADD 5 TO E(K) ON SIZE ERROR CONTINUE END-ADD
           END-PERFORM
           IF E(K) > 0
               DISPLAY "E(K) IS SET"
           END-IF
           DISPLAY T
           DISPLAY M
           STOP RUN.
