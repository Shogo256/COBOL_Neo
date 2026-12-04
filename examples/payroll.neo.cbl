      * SPDX-License-Identifier: AGPL-3.0-only
       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYROLL IS NEO PROGRAM.
      * Reads hours worked, validates each record, and prints the pay.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT HOURS-FILE ASSIGN TO "hours.dat"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS WS-STATUS.
       DATA DIVISION.
       FILE SECTION.
       FD  HOURS-FILE.
       01  HOURS-REC UNTRUSTED.
           05  HR-EMP-ID       PIC 9(4).
           05  HR-HOURS        PIC 9(3)V9 RANGE 0 THRU 200.0.
           05  HR-RATE         PIC 9(3)V99 RANGE 1 THRU 500.
       WORKING-STORAGE SECTION.
       01  WS-STATUS           PIC XX.
           88  WS-OK           VALUE "00".
           88  WS-EOF          VALUE "10".
       01  WS-PAY              PIC 9(6)V99.
       01  WS-TOTAL            PIC 9(8)V99 VALUE 0.
       01  WS-BAD              PIC 9(4) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT HOURS-FILE
           IF NOT WS-OK
               DISPLAY "CANNOT OPEN HOURS FILE: " WS-STATUS
               STOP RUN
           END-IF
           PERFORM READ-NEXT
           PERFORM UNTIL WS-EOF
               PERFORM PAY-ONE
               PERFORM READ-NEXT
           END-PERFORM
           CLOSE HOURS-FILE
           IF NOT WS-OK
               DISPLAY "CLOSE FAILED: " WS-STATUS
           END-IF
           DISPLAY "TOTAL " WS-TOTAL " REJECTED " WS-BAD
           STOP RUN.
       READ-NEXT.
           READ HOURS-FILE
           IF NOT WS-OK AND NOT WS-EOF
               DISPLAY "READ FAILED: " WS-STATUS
               STOP RUN
           END-IF.
       PAY-ONE.
           VALIDATE HOURS-REC
               INVALID
                   ADD 1 TO WS-BAD
                       ON SIZE ERROR DISPLAY "TOO MANY BAD RECORDS"
                   END-ADD
               NOT INVALID
                   COMPUTE WS-PAY ROUNDED = HR-HOURS * HR-RATE
                   ADD WS-PAY TO WS-TOTAL
                       ON SIZE ERROR DISPLAY "TOTAL OVERFLOW"
                   END-ADD
                   DISPLAY HR-EMP-ID " " WS-PAY
           END-VALIDATE.
