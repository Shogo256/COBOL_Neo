      * SPDX-License-Identifier: AGPL-3.0-only
      * The object of OCCURS DEPENDING ON past the most its table has:
      * the check COBOL Neo writes stops the run before the group is
      * taken at a length it does not have.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. VARYING-STOPS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  COUNTS.
           05  USED            PIC 9(2).
       01  LIST-REC.
           05  L-ENTRIES.
               10  L-ENTRY     PIC X(3) OCCURS 1 TO 5 TIMES
                               DEPENDING ON USED.
       01  SHOWN               PIC X(15).
       PROCEDURE DIVISION.
       MAIN-PARA.
      * USED is set through its group, so that nothing is known of it.
           MOVE "05" TO COUNTS.
           MOVE "AAABBBCCCDDDEEE" TO LIST-REC.
           MOVE "03" TO COUNTS.
           MOVE L-ENTRIES TO SHOWN.
           DISPLAY "WITH 03 [" SHOWN "]".
           MOVE "05" TO COUNTS.
           MOVE L-ENTRIES TO SHOWN.
           DISPLAY "WITH 05 [" SHOWN "]".
           MOVE "06" TO COUNTS.
           MOVE L-ENTRIES TO SHOWN.
           DISPLAY "NOT REACHED [" SHOWN "]".
           STOP RUN.
