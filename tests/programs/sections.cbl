      * SPDX-License-Identifier: AGPL-3.0-only
      * Sections: performed whole, by paragraph, through one another;
      * a paragraph name that two sections have; an empty section.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. SECTIONS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  N                   PIC 9(4) VALUE 0.
       PROCEDURE DIVISION.
       MAIN SECTION.
           DISPLAY "MAIN".
       MAIN-GO.
           PERFORM WORK.
           PERFORM STEP-A OF WORK.
           PERFORM STEP-A OF SECOND THRU STEP-B OF SECOND.
           PERFORM STEP-B OF WORK THRU SECOND.
           PERFORM WORK 2 TIMES.
           PERFORM EMPTY.
           DISPLAY "N " N.
           STOP RUN.
       MAIN-B.
           DISPLAY "NOT REACHED".
       WORK SECTION.
           ADD 1 TO N.
       STEP-A.
           ADD 10 TO N.
           DISPLAY "WORK A " N.
       STEP-B.
           DISPLAY "WORK B " N.
           GO TO WORK-EXIT.
       STEP-C.
           DISPLAY "SKIPPED".
       WORK-EXIT.
           EXIT.
       SECOND SECTION.
       STEP-A.
           ADD 100 TO N.
           DISPLAY "SECOND A " N.
           PERFORM STEP-B.
       STEP-B.
           DISPLAY "SECOND B " N.
       EMPTY SECTION.
       LAST-ONE SECTION.
           DISPLAY "LAST".
