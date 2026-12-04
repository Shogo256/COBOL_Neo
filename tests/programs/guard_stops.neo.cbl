      * SPDX-License-Identifier: AGPL-3.0-only
      * A subscript that leaves its table: the generated check stops
      * the program with a message and RETURN-CODE 16, before the
      * store that would have gone outside.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. GUARD-STOPS IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  T.
           05  E               PIC 9(3) OCCURS 10 TIMES VALUE 0.
       01  AFTER-T             PIC X(6) VALUE "INTACT".
       01  K                   PIC 9(4) VALUE 8.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM STORE-ONE 5 TIMES
           DISPLAY "NOT REACHED"
           STOP RUN.
       STORE-ONE.
           MOVE 999 TO E(K)
           DISPLAY "STORED AT " K " " AFTER-T
           ADD 1 TO K ON SIZE ERROR CONTINUE END-ADD.
