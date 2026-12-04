      * SPDX-License-Identifier: AGPL-3.0-only
       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYSLIP.
      *    WRITES A PAY FILE OF PACKED DECIMAL RECORDS, READS IT BACK
      *    AND WORKS OUT TAX AND NET PAY BY DEPARTMENT.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT PAY-FILE ASSIGN TO "PAYFILE"
               FILE STATUS IS WS-STATUS.
       DATA DIVISION.
       FILE SECTION.
       FD  PAY-FILE
           RECORDING MODE IS F
           BLOCK CONTAINS 0 RECORDS
           RECORD CONTAINS 20 CHARACTERS.
       01  PAY-REC.
           05  PAY-EMP             PIC 9(4).
           05  PAY-HOURS           PIC S9(3)V9 COMP-3.
           05  PAY-RATE            PIC S9(3)V99 COMP-3.
           05  PAY-GROSS           PIC S9(5)V99 COMP-3.
           05  PAY-DEPT            PIC XX.
           05  FILLER              PIC X(4).
       WORKING-STORAGE SECTION.
       01  WS-STATUS               PIC XX.
       01  WS-I                    PIC 9(2).
       01  WS-TAX                  PIC S9(5)V99 COMP-3.
       01  WS-NET                  PIC S9(5)V99.
       01  WS-WEEKS                PIC 9(2).
       01  WS-REM                  PIC 9(2)V9.
       01  WS-DEPT-TOTALS.
           05  WS-DEPT-NET         PIC S9(7)V99 COMP-3 OCCURS 3 TIMES.
       01  WS-DEPT-NO              PIC 9.
       01  WS-EMP-X                PIC X(4).
       01  WS-AMOUNT.
           05  WS-AMT-NUM          PIC 9(5)V99.
           05  WS-AMT-PARTS REDEFINES WS-AMT-NUM.
               10  WS-AMT-WHOLE    PIC 9(5).
               10  WS-AMT-CENTS    PIC 99.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT PAY-FILE.
           PERFORM WRITE-ONE VARYING WS-I FROM 1 BY 1 UNTIL WS-I > 6.
           CLOSE PAY-FILE.
           MOVE ZERO TO WS-DEPT-NET (1) WS-DEPT-NET (2)
               WS-DEPT-NET (3).
           OPEN INPUT PAY-FILE.
       READ-LOOP.
           READ PAY-FILE AT END GO TO FINISH.
           MULTIPLY PAY-GROSS BY 0.2275 GIVING WS-TAX ROUNDED.
           SUBTRACT WS-TAX FROM PAY-GROSS GIVING WS-NET.
           DIVIDE PAY-HOURS BY 40 GIVING WS-WEEKS REMAINDER WS-REM.
           MOVE PAY-EMP TO WS-EMP-X.
           MOVE WS-NET TO WS-AMT-NUM.
           IF PAY-DEPT = "A1" MOVE 1 TO WS-DEPT-NO
           ELSE IF PAY-DEPT = "B2" MOVE 2 TO WS-DEPT-NO
           ELSE MOVE 3 TO WS-DEPT-NO.
           ADD WS-NET TO WS-DEPT-NET (WS-DEPT-NO).
           DISPLAY WS-EMP-X " " PAY-HOURS " " PAY-RATE " " PAY-GROSS
               " " WS-TAX " " WS-NET " " WS-WEEKS " " WS-REM " "
               WS-AMT-WHOLE "." WS-AMT-CENTS.
           GO TO READ-LOOP.
       FINISH.
           CLOSE PAY-FILE.
           DISPLAY "DEPT " WS-DEPT-NET (1) " " WS-DEPT-NET (2) " "
               WS-DEPT-NET (3).
           STOP RUN.
       WRITE-ONE.
           MOVE SPACES TO PAY-REC.
           COMPUTE PAY-EMP = 1000 + WS-I * 11.
           COMPUTE PAY-HOURS = WS-I * 37.5 - 20.
           COMPUTE PAY-RATE = 9.75 + WS-I * WS-I * 1.5.
           MULTIPLY PAY-HOURS BY PAY-RATE GIVING PAY-GROSS ROUNDED.
           IF WS-I < 3 MOVE "A1" TO PAY-DEPT
           ELSE IF WS-I < 5 MOVE "B2" TO PAY-DEPT
           ELSE MOVE "C3" TO PAY-DEPT.
           WRITE PAY-REC.
