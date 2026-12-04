      * SPDX-License-Identifier: AGPL-3.0-only
       IDENTIFICATION DIVISION.
       PROGRAM-ID. INVTABLE.
      *    LOOKS UP PART NUMBERS IN A TABLE BUILT INTO THE PROGRAM.
      *    THE HEADING IS PRINTED ONCE, BY A SWITCH SET WITH ALTER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  PART-DATA.
           05  FILLER              PIC X(12) VALUE "A100BOLT 025".
           05  FILLER              PIC X(12) VALUE "B200NUT  100".
           05  FILLER              PIC X(12) VALUE "C300GEAR 007".
           05  FILLER              PIC X(12) VALUE "D400CHAIN999".
       01  PART-TABLE REDEFINES PART-DATA.
           05  PART-ENTRY OCCURS 4 TIMES.
               10  PART-CODE       PIC X(4).
               10  PART-NAME       PIC X(5).
               10  PART-QTY        PIC 9(3).
       01  WS-SUB                  PIC 9(2) VALUE 0.
       01  WS-WANTED               PIC X(4).
       01  WS-QTY-X                PIC X(3).
       01  WS-QTY                  PIC 9(3) COMP-3.
       01  WS-TOTAL                PIC 9(3) VALUE 0.
       01  WS-TWICE                PIC 9(3).
       01  WS-REQUESTS.
           05  FILLER              PIC X(4) VALUE "C300".
           05  FILLER              PIC X(4) VALUE "Z999".
           05  FILLER              PIC X(4) VALUE "D400".
       01  WS-REQ-TABLE REDEFINES WS-REQUESTS.
           05  WS-REQ              PIC X(4) OCCURS 3 TIMES.
       01  WS-REQ-NO               PIC 9 VALUE 0.
       PROCEDURE DIVISION.
       MAIN-LINE.
           PERFORM NEXT-REQUEST THRU NEXT-REQUEST-EXIT 3 TIMES.
           DISPLAY "TOTAL " WS-TOTAL.
           STOP RUN.
       NEXT-REQUEST.
           ADD 1 TO WS-REQ-NO.
           MOVE WS-REQ (WS-REQ-NO) TO WS-WANTED.
           GO TO HEADING-SWITCH.
       HEADING-SWITCH.
           GO TO PRINT-HEADING.
       PRINT-HEADING.
           DISPLAY "CODE NAME  QTY".
           ALTER HEADING-SWITCH TO PROCEED TO FIND-PART.
       FIND-PART.
           MOVE 1 TO WS-SUB.
       FIND-LOOP.
           IF WS-SUB > 4
               DISPLAY WS-WANTED " NOT ON FILE"
               GO TO NEXT-REQUEST-EXIT.
           IF PART-CODE (WS-SUB) = WS-WANTED
               GO TO FOUND-PART.
           ADD 1 TO WS-SUB.
           GO TO FIND-LOOP.
       FOUND-PART.
           MOVE PART-QTY (WS-SUB) TO WS-QTY-X.
           MOVE WS-QTY-X TO WS-QTY.
           ADD WS-QTY TO WS-TOTAL.
           MULTIPLY WS-QTY BY 2 GIVING WS-TWICE.
           DISPLAY PART-CODE (WS-SUB) " " PART-NAME (WS-SUB) " "
               WS-QTY " " WS-TWICE.
       NEXT-REQUEST-EXIT.
           EXIT.
