      * SPDX-License-Identifier: AGPL-3.0-only
      * Tables: one and two dimensions, VALUE on every element, a
      * subscript plus or minus a constant, groups that repeat.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. TABLES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  MONTHS.
           05  MONTH-DAYS      PIC 9(2) OCCURS 12 TIMES VALUE 31.
       01  GRID.
           05  GRID-ROW OCCURS 3 TIMES.
               10  CELL        PIC S9(3) COMP-3 OCCURS 4 TIMES VALUE 0.
               10  ROW-SUM     PIC S9(5) VALUE 0.
       01  PEOPLE.
           05  PERSON OCCURS 3 TIMES.
               10  P-NAME      PIC X(6).
               10  P-AGE       PIC 9(3).
       01  I                   PIC 9(2).
       01  J                   PIC 9(2).
       01  TOTAL               PIC S9(7) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 28 TO MONTH-DAYS(2)
           MOVE 30 TO MONTH-DAYS(4) MONTH-DAYS(6) MONTH-DAYS(9)
               MONTH-DAYS(11)
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 12
               ADD MONTH-DAYS(I) TO TOTAL
           END-PERFORM
           DISPLAY "DAYS " TOTAL
           DISPLAY MONTHS
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 3
               PERFORM VARYING J FROM 1 BY 1 UNTIL J > 4
                   COMPUTE CELL(I, J) = I * 10 + J - 25
                   ADD CELL(I, J) TO ROW-SUM(I)
               END-PERFORM
           END-PERFORM
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 3
               DISPLAY "ROW " I " " CELL(I, 1) " " CELL(I, 2) " "
                   CELL(I, 3) " " CELL(I, 4) " SUM " ROW-SUM(I)
           END-PERFORM
           PERFORM VARYING I FROM 2 BY 1 UNTIL I > 3
               COMPUTE CELL(I, 1) = CELL(I - 1, 1) + CELL(I, 4)
               MOVE CELL(I - 1, 4) TO CELL(I, 2)
           END-PERFORM
           DISPLAY "SHIFTED " CELL(2, 1) " " CELL(3, 1) " " CELL(3, 2)
           MOVE "ALICE" TO P-NAME(1)
           MOVE 30 TO P-AGE(1)
           MOVE PERSON(1) TO PERSON(3)
           MOVE "BOB" TO P-NAME(2)
           MOVE 101 TO P-AGE(2)
           ADD 1 TO P-AGE(3)
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 3
               DISPLAY "[" P-NAME(I) "] " P-AGE(I)
           END-PERFORM
           DISPLAY "[" PEOPLE "]"
           MOVE 2 TO I
           IF P-AGE(I) > P-AGE(I + 1) AND P-NAME(I - 1) = "ALICE"
               DISPLAY "BOB IS OLDEST"
           END-IF
           STOP RUN.
