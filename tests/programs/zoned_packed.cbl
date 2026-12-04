      * SPDX-License-Identifier: AGPL-3.0-only
      * Zoned and packed decimal as bytes: every sign and size class is
      * stored at its edges and written to a file, so the encodings
      * themselves are compared, not just what DISPLAY makes of them.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ZONEDPACKED.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OUT-FILE ASSIGN TO "encodings.dat"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS WS-FS.
       DATA DIVISION.
       FILE SECTION.
       FD  OUT-FILE.
       01  OUT-REC.
           05  O-ZS            PIC S9(5).
           05  O-ZU            PIC 9(5).
           05  O-ZF            PIC S9(3)V99.
           05  O-PS            PIC S9(5) COMP-3.
           05  O-PU            PIC 9(5) COMP-3.
           05  O-PE            PIC S9(4) COMP-3.
           05  O-PF            PIC S9(3)V99 COMP-3.
           05  O-P1            PIC S9 COMP-3.
           05  O-P18           PIC S9(18) COMP-3.
           05  O-Z18           PIC S9(18).
       WORKING-STORAGE SECTION.
       01  WS-FS               PIC XX.
       01  WS-N                PIC S9(5)V99.
       01  WS-BIG              PIC S9(18).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-FILE
           IF WS-FS NOT = "00"
               DISPLAY "OPEN " WS-FS
               STOP RUN
           END-IF
           MOVE 0 TO WS-N
           MOVE 0 TO WS-BIG
           PERFORM PUT-ONE
           MOVE 1 TO WS-N
           MOVE 1 TO WS-BIG
           PERFORM PUT-ONE
           MOVE -1 TO WS-N
           MOVE -1 TO WS-BIG
           PERFORM PUT-ONE
           MOVE 99999.99 TO WS-N
           MOVE 999999999999999999 TO WS-BIG
           PERFORM PUT-ONE
           MOVE -99999.99 TO WS-N
           MOVE -999999999999999999 TO WS-BIG
           PERFORM PUT-ONE
           MOVE 12345.67 TO WS-N
           MOVE 123456789012345678 TO WS-BIG
           PERFORM PUT-ONE
           MOVE -12345.67 TO WS-N
           MOVE -100000000000000000 TO WS-BIG
           PERFORM PUT-ONE
           MOVE -0.01 TO WS-N
           MOVE -10 TO WS-BIG
           PERFORM PUT-ONE
           MOVE 908.07 TO WS-N
           MOVE 900000000000000009 TO WS-BIG
           PERFORM PUT-ONE
           CLOSE OUT-FILE
           IF WS-FS NOT = "00"
               DISPLAY "CLOSE " WS-FS
           END-IF
           STOP RUN.
       PUT-ONE.
           COMPUTE O-ZS TRUNCATED = WS-N
           COMPUTE O-ZU TRUNCATED = WS-N
           COMPUTE O-ZF TRUNCATED = WS-N
           COMPUTE O-PS TRUNCATED = WS-N
           COMPUTE O-PU TRUNCATED = WS-N
           COMPUTE O-PE TRUNCATED = WS-N
           COMPUTE O-PF TRUNCATED = WS-N
           COMPUTE O-P1 TRUNCATED = WS-N
           COMPUTE O-P18 = WS-BIG
           COMPUTE O-Z18 = WS-BIG
           PERFORM NO-NEGATIVE-ZERO
           DISPLAY O-ZS " " O-ZU " " O-ZF " " O-PS " " O-PU " " O-PE
               " " O-PF " " O-P1
           DISPLAY O-P18 " " O-Z18
           WRITE OUT-REC
           IF WS-FS NOT = "00"
               DISPLAY "WRITE " WS-FS
               STOP RUN
           END-IF.
      * The sign a zero is stored with is not compared.
       NO-NEGATIVE-ZERO.
           IF O-ZS = 0 MOVE 0 TO O-ZS END-IF
           IF O-ZF = 0 MOVE 0 TO O-ZF END-IF
           IF O-PS = 0 MOVE 0 TO O-PS END-IF
           IF O-PE = 0 MOVE 0 TO O-PE END-IF
           IF O-PF = 0 MOVE 0 TO O-PF END-IF
           IF O-P1 = 0 MOVE 0 TO O-P1 END-IF.
