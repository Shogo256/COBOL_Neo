      * SPDX-License-Identifier: AGPL-3.0-only
      * Division: how many digits a quotient carries, what is left when
      * it is multiplied back, REMAINDER, and division by zero.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. DIVISION.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  ONE                 PIC 9 VALUE 1.
       01  THREE               PIC 9 VALUE 3.
       01  SEVEN               PIC S9 VALUE -7.
       01  ZERO-N              PIC 9 VALUE 0.
       01  F18                 PIC SV9(18).
       01  I18                 PIC S9(18).
       01  D9                  PIC S9(9)V9(9).
       01  A                   PIC 9V99 VALUE 1.00.
       01  B                   PIC 9V9(4) VALUE 3.0000.
       01  P                   PIC S9(7)V99 COMP-3 VALUE 1000.00.
       01  Q                   PIC S9(5) VALUE 0.
       01  REM                 PIC S9(5)V99 VALUE 0.
       01  QD                  PIC S9(3)V9 VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           COMPUTE F18 = ONE / THREE
           DISPLAY "1/3            " F18
           COMPUTE F18 ROUNDED = 2 / THREE
           DISPLAY "2/3 ROUNDED    " F18
           COMPUTE F18 = ONE / SEVEN
           DISPLAY "1/-7           " F18
           COMPUTE D9 = ONE / THREE * THREE
           DISPLAY "1/3*3          " D9
           COMPUTE D9 ROUNDED = ONE / THREE * THREE
           DISPLAY "1/3*3 ROUNDED  " D9
           COMPUTE D9 = A / B
           DISPLAY "1.00/3.0000    " D9
           COMPUTE D9 = B / A
           DISPLAY "3.0000/1.00    " D9
           COMPUTE D9 = P / THREE / THREE / THREE
           DISPLAY "1000/27        " D9
           COMPUTE D9 = P / (THREE * THREE * THREE)
           DISPLAY "1000/(27)      " D9
           COMPUTE I18 = 999999999999999999 / SEVEN
           DISPLAY "LARGE/-7       " I18
           COMPUTE I18 = 100000000000000000 / 0.3
           DISPLAY "1E17/0.3       " I18
           COMPUTE D9 = 1 / 3 + 1 / 3 + 1 / 3
           DISPLAY "THIRDS         " D9
           DIVIDE 7 INTO 100 GIVING Q REMAINDER REM
           DISPLAY "100/7          " Q " " REM
           DIVIDE -7 INTO 100 GIVING Q REMAINDER REM
           DISPLAY "100/-7         " Q " " REM
           DIVIDE 7 INTO -100 GIVING Q REMAINDER REM
           DISPLAY "-100/7         " Q " " REM
           DIVIDE 100 BY 7 GIVING QD REMAINDER REM
           DISPLAY "100/7 ONE DEC  " QD " " REM
           DIVIDE 100 BY 7 GIVING QD ROUNDED REMAINDER REM
           DISPLAY "SAME ROUNDED   " QD " " REM
           DIVIDE 0.7 INTO 10 GIVING Q REMAINDER REM
           DISPLAY "10/0.7         " Q " " REM
           DIVIDE P BY 3 GIVING Q REMAINDER REM
           DISPLAY "1000.00/3      " Q " " REM
           MOVE 50 TO Q
           DIVIDE 8 INTO Q
           DISPLAY "50/8 INTO      " Q
           MOVE 77 TO Q
           DIVIDE ZERO-N INTO Q
           DISPLAY "BY ZERO        " Q
           DIVIDE ZERO-N INTO Q
               ON SIZE ERROR DISPLAY "SIZE ERROR ON ZERO"
               NOT ON SIZE ERROR DISPLAY "NO ERROR"
           END-DIVIDE
           COMPUTE Q = ONE / ZERO-N
               ON SIZE ERROR DISPLAY "SIZE ERROR IN COMPUTE"
           END-COMPUTE
           COMPUTE Q = THREE + ONE / ZERO-N
           DISPLAY "STILL          " Q
           DIVIDE ZERO-N INTO 5 GIVING Q REMAINDER REM
               ON SIZE ERROR DISPLAY "SIZE ERROR WITH REMAINDER"
           END-DIVIDE
           DISPLAY "UNCHANGED      " Q " " REM
           COMPUTE Q = ZERO-N / THREE
           DISPLAY "0/3            " Q
           STOP RUN.
