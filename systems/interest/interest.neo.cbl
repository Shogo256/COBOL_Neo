      * SPDX-License-Identifier: AGPL-3.0-only
      * INTEREST: a small system. One program, one input, two outputs.
      *
      * Reads the day's account balances, works out the interest each
      * account has earned, the tax withheld on it and what is paid,
      * and writes one line for each account to the payment file. A
      * record that does not pass VALIDATE goes to the reject file with
      * the reason. Totals are kept for each kind of account and shown
      * at the end, with a count that must agree with the input.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. INTEREST IS NEO PROGRAM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT BALANCES ASSIGN TO "balances.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-IN.
           SELECT PAYMENTS ASSIGN TO "payments.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-PAY.
           SELECT REJECTS ASSIGN TO "rejects.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-REJ.
       DATA DIVISION.
       FILE SECTION.
       FD  BALANCES.
       01  BAL-REC UNTRUSTED.
           05  BAL-ACCOUNT     PIC 9(6) RANGE 100000 THRU 999999.
           05  BAL-KIND        PIC X.
           05  BAL-AMOUNT      PIC 9(9)V99.
           05  BAL-RATE        PIC 9V9(4) RANGE 0 THRU 0.2000.
           05  BAL-DAYS        PIC 9(3) RANGE 1 THRU 366.
       FD  PAYMENTS.
       01  PAY-REC.
           05  PAY-ACCOUNT     PIC 9(6).
           05  PAY-SEP-1       PIC X.
           05  PAY-KIND        PIC X.
           05  PAY-SEP-2       PIC X.
           05  PAY-INTEREST    PIC 9(9)V99.
           05  PAY-SEP-3       PIC X.
           05  PAY-TAX         PIC 9(9)V99.
           05  PAY-SEP-4       PIC X.
           05  PAY-NET         PIC 9(9)V99.
       FD  REJECTS.
       01  REJ-REC             PIC X(26).
       WORKING-STORAGE SECTION.
       01  FS-IN               PIC XX.
           88  IN-OK           VALUE "00".
           88  IN-END          VALUE "10".
       01  FS-PAY              PIC XX.
           88  PAY-OK          VALUE "00".
       01  FS-REJ              PIC XX.
           88  REJ-OK          VALUE "00".
       01  TAX-RATE            PIC V9(5) VALUE 0.20315.
       01  WK-INTEREST         PIC 9(9)V99.
       01  WK-TAX              PIC 9(9)V99.
       01  WK-NET              PIC S9(9)V99.
       01  WK-REASON           PIC X(10) VALUE SPACES.
       01  WK-KIND-NO          PIC 9 VALUE 1.
       01  COUNTS.
           05  CNT-READ        PIC 9(7) VALUE 0.
           05  CNT-PAID        PIC 9(7) VALUE 0.
           05  CNT-REJECTED    PIC 9(7) VALUE 0.
           05  CNT-CHECK       PIC 9(8) VALUE 0.
       01  KIND-TOTALS.
           05  KIND-TOTAL OCCURS 3 TIMES.
               10  KT-COUNT    PIC 9(7) VALUE 0.
               10  KT-INTEREST PIC 9(11)V99 VALUE 0.
               10  KT-TAX      PIC 9(11)V99 VALUE 0.
       01  KIND-NAMES.
           05  FILLER          PIC X(8) VALUE "SAVINGS ".
           05  FILLER          PIC X(8) VALUE "CURRENT ".
           05  FILLER          PIC X(8) VALUE "TERM    ".
       01  KIND-NAME-TABLE REDEFINES KIND-NAMES.
           05  KIND-NAME       PIC X(8) OCCURS 3 TIMES.
       01  K                   PIC 9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM OPEN-FILES
           PERFORM READ-BALANCE
           PERFORM UNTIL IN-END
               PERFORM HANDLE-BALANCE
               PERFORM READ-BALANCE
           END-PERFORM
           PERFORM CLOSE-FILES
           PERFORM SHOW-TOTALS
           STOP RUN.
       OPEN-FILES.
           OPEN INPUT BALANCES
           IF NOT IN-OK
               DISPLAY "INTEREST: CANNOT OPEN BALANCES, STATUS " FS-IN
               MOVE 12 TO RETURN-CODE
               STOP RUN
           END-IF
           OPEN OUTPUT PAYMENTS
           IF NOT PAY-OK
               DISPLAY "INTEREST: CANNOT OPEN PAYMENTS, STATUS " FS-PAY
               STOP RUN
           END-IF
           OPEN OUTPUT REJECTS
           IF NOT REJ-OK
               DISPLAY "INTEREST: CANNOT OPEN REJECTS, STATUS " FS-REJ
               STOP RUN
           END-IF.
       READ-BALANCE.
           READ BALANCES
           IF NOT IN-OK AND NOT IN-END
               DISPLAY "INTEREST: READ FAILED, STATUS " FS-IN
               STOP RUN
           END-IF
           IF IN-OK
               ADD 1 TO CNT-READ
                   ON SIZE ERROR
                       DISPLAY "INTEREST: TOO MANY RECORDS"
                       STOP RUN
               END-ADD
           END-IF.
       HANDLE-BALANCE.
           VALIDATE BAL-REC
               INVALID
                   MOVE "NOT VALID" TO WK-REASON
                   PERFORM WRITE-REJECT
               NOT INVALID
                   EVALUATE BAL-KIND
                       WHEN "S" MOVE 1 TO WK-KIND-NO
                           PERFORM PAY-THE-INTEREST
                       WHEN "C" MOVE 2 TO WK-KIND-NO
                           PERFORM PAY-THE-INTEREST
                       WHEN "T" MOVE 3 TO WK-KIND-NO
                           PERFORM PAY-THE-INTEREST
                       WHEN OTHER
                           MOVE "BAD KIND" TO WK-REASON
                           PERFORM WRITE-REJECT
                   END-EVALUATE
           END-VALIDATE.
      * Interest for the days held, on a year of 365 days, rounded to
      * the nearest yen and sen, halves to the even one. The tax is cut
      * off, not rounded: the account holder keeps the fraction.
       PAY-THE-INTEREST.
           COMPUTE WK-INTEREST ROUNDED MODE IS NEAREST-EVEN =
               BAL-AMOUNT * BAL-RATE * BAL-DAYS / 365
           COMPUTE WK-TAX TRUNCATED = WK-INTEREST * TAX-RATE
           COMPUTE WK-NET = WK-INTEREST - WK-TAX
           IF WK-NET IS NEGATIVE
               DISPLAY "INTEREST: TAX ABOVE INTEREST, " BAL-ACCOUNT
               MOVE 12 TO RETURN-CODE
               STOP RUN
           END-IF
           MOVE BAL-ACCOUNT TO PAY-ACCOUNT
           MOVE BAL-KIND TO PAY-KIND
           MOVE SPACE TO PAY-SEP-1 PAY-SEP-2 PAY-SEP-3 PAY-SEP-4
           MOVE WK-INTEREST TO PAY-INTEREST
           MOVE WK-TAX TO PAY-TAX
           MOVE WK-NET TO PAY-NET
           WRITE PAY-REC
           IF NOT PAY-OK
               DISPLAY "INTEREST: WRITE FAILED, STATUS " FS-PAY
               STOP RUN
           END-IF
           ADD 1 TO CNT-PAID KT-COUNT(WK-KIND-NO)
               ON SIZE ERROR
                   DISPLAY "INTEREST: COUNT TOO LARGE"
                   STOP RUN
           END-ADD
           ADD WK-INTEREST TO KT-INTEREST(WK-KIND-NO)
               ON SIZE ERROR
                   DISPLAY "INTEREST: TOTAL TOO LARGE"
                   STOP RUN
           END-ADD
           ADD WK-TAX TO KT-TAX(WK-KIND-NO)
               ON SIZE ERROR
                   DISPLAY "INTEREST: TOTAL TOO LARGE"
                   STOP RUN
           END-ADD.
      * The record goes out whole, as it came in: WRITE ... FROM is
      * the one way an unvalidated record may leave the program.
       WRITE-REJECT.
           DISPLAY "REJECTED RECORD " CNT-READ ": " WK-REASON
           WRITE REJ-REC FROM BAL-REC
           IF NOT REJ-OK
               DISPLAY "INTEREST: REJECT WRITE FAILED, STATUS " FS-REJ
               STOP RUN
           END-IF
           ADD 1 TO CNT-REJECTED
               ON SIZE ERROR
                   DISPLAY "INTEREST: COUNT TOO LARGE"
                   STOP RUN
           END-ADD.
       CLOSE-FILES.
           CLOSE BALANCES
           IF NOT IN-OK
               DISPLAY "INTEREST: CLOSE FAILED, STATUS " FS-IN
           END-IF
           CLOSE PAYMENTS
           IF NOT PAY-OK
               DISPLAY "INTEREST: CLOSE FAILED, STATUS " FS-PAY
           END-IF
           CLOSE REJECTS
           IF NOT REJ-OK
               DISPLAY "INTEREST: CLOSE FAILED, STATUS " FS-REJ
           END-IF.
       SHOW-TOTALS.
           PERFORM VARYING K FROM 1 BY 1 UNTIL K > 3
               DISPLAY KIND-NAME(K) " " KT-COUNT(K) " " KT-INTEREST(K)
                   " " KT-TAX(K)
           END-PERFORM
           COMPUTE CNT-CHECK = CNT-PAID + CNT-REJECTED
           DISPLAY "READ " CNT-READ " PAID " CNT-PAID " REJECTED "
               CNT-REJECTED
           IF CNT-CHECK NOT = CNT-READ
               DISPLAY "INTEREST: COUNTS DO NOT AGREE"
               MOVE 8 TO RETURN-CODE
           END-IF.
