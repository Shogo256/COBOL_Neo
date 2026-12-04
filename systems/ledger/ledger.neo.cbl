      * SPDX-License-Identifier: AGPL-3.0-only
      * LEDGER: a system of middle size. One program; two inputs (the
      * account master and the day's transactions) and three outputs
      * (the new master, a journal, the rejects).
      *
      * The master is loaded into a table. Each transaction is checked
      * (VALIDATE, then the rules of the bank), applied to the table,
      * and written to the journal with the balance it left. What is
      * refused goes to the reject file as it came, with the reason in
      * the journal. At the end the table is written out as the new
      * master, and the books are proved: what was there, plus what
      * came in, less what went out and the fees taken, must be what
      * is there now.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. LEDGER IS NEO PROGRAM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OLD-MASTER ASSIGN TO "master.dat"
               FILE STATUS IS FS-OLD.
           SELECT NEW-MASTER ASSIGN TO "master.new"
               FILE STATUS IS FS-NEW.
           SELECT TRANSACTIONS ASSIGN TO "transactions.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-TX.
           SELECT JOURNAL ASSIGN TO "journal.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-JRN.
           SELECT REJECTS ASSIGN TO "rejects.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-REJ.
       DATA DIVISION.
       FILE SECTION.
       FD  OLD-MASTER
           RECORD CONTAINS 31 CHARACTERS.
       01  OLD-REC UNTRUSTED.
           05  OLD-NO          PIC 9(6) RANGE 100000 THRU 999999.
           05  OLD-NAME        PIC X(12).
           05  OLD-BALANCE     PIC S9(11)V99 COMP-3.
           05  OLD-LIMIT       PIC 9(9) COMP-3.
           05  OLD-STATUS      PIC X.
       FD  NEW-MASTER
           RECORD CONTAINS 31 CHARACTERS.
       01  NEW-REC.
           05  NEW-NO          PIC 9(6).
           05  NEW-NAME        PIC X(12).
           05  NEW-BALANCE     PIC S9(11)V99 COMP-3.
           05  NEW-LIMIT       PIC 9(9) COMP-3.
           05  NEW-STATUS      PIC X.
       FD  TRANSACTIONS.
       01  TX-REC UNTRUSTED.
           05  TX-KIND         PIC X.
               88  TX-DEPOSIT  VALUE "D".
               88  TX-WITHDRAW VALUE "W".
               88  TX-TRANSFER VALUE "T".
           05  TX-SEQ          PIC 9(6) RANGE 1 THRU 999999.
           05  TX-CASH.
               10  TX-ACCOUNT  PIC 9(6) RANGE 100000 THRU 999999.
               10  TX-AMOUNT   PIC 9(9)V99
                               RANGE 0.01 THRU 999999999.99.
               10  FILLER      PIC X(6).
           05  TX-MOVE REDEFINES TX-CASH DISCRIMINATED BY TX-KIND.
               10  TX-FROM     PIC 9(6) RANGE 100000 THRU 999999.
               10  TX-TO       PIC 9(6) RANGE 100000 THRU 999999.
               10  TX-M-AMOUNT PIC 9(9)V99
                               RANGE 0.01 THRU 999999999.99.
       FD  JOURNAL.
       01  JRN-REC.
           05  JRN-SEQ         PIC 9(6).
           05  JRN-S1          PIC X.
           05  JRN-KIND        PIC X.
           05  JRN-S2          PIC X.
           05  JRN-RESULT      PIC X(8).
           05  JRN-S3          PIC X.
           05  JRN-ACCOUNT     PIC 9(6).
           05  JRN-S4          PIC X.
           05  JRN-AMOUNT      PIC 9(9)V99.
           05  JRN-S5          PIC X.
           05  JRN-FEE         PIC 9(3).
           05  JRN-S6          PIC X.
           05  JRN-BALANCE     PIC S9(11)V99.
       FD  REJECTS.
       01  REJ-REC             PIC X(30).
       WORKING-STORAGE SECTION.
       01  FS-OLD              PIC XX.
           88  OLD-OK          VALUE "00".
           88  OLD-END         VALUE "10".
       01  FS-NEW              PIC XX.
           88  NEW-OK          VALUE "00".
       01  FS-TX               PIC XX.
           88  TX-OK           VALUE "00".
           88  TX-END          VALUE "10".
       01  FS-JRN              PIC XX.
           88  JRN-OK          VALUE "00".
       01  FS-REJ              PIC XX.
           88  REJ-OK          VALUE "00".
      * The accounts, in ascending order of number, as the master has
      * them. ACCT-COUNT says how many of the 200 places are in use.
       01  ACCT-COUNT          PIC 9(3) VALUE 0.
       01  ACCT-TABLE.
           05  ACCT OCCURS 200 TIMES.
               10  A-NO        PIC 9(6) VALUE 0.
               10  A-NAME      PIC X(12) VALUE SPACES.
               10  A-BALANCE   PIC S9(11)V99 COMP-3 VALUE 0.
               10  A-LIMIT     PIC 9(9) COMP-3 VALUE 0.
               10  A-STATUS    PIC X VALUE "C".
                   88  A-ACTIVE VALUE "A".
                   88  A-FROZEN VALUE "F".
                   88  A-CLOSED VALUE "C".
       01  I                   PIC 9(3) VALUE 0.
       01  LAST-NO             PIC 9(6) VALUE 0.
      * Where a wanted account is in the table; 0 when it is not there.
       01  WANTED-NO           PIC 9(6) VALUE 0.
       01  FOUND-AT            PIC 9(3) VALUE 0.
       01  FROM-AT             PIC 9(3) VALUE 0.
       01  TO-AT               PIC 9(3) VALUE 0.
       01  WK-AMOUNT           PIC 9(9)V99 VALUE 0.
       01  WK-FEE              PIC 9(3) VALUE 0.
       01  WK-NEEDED           PIC S9(11)V99 VALUE 0.
       01  WK-FLOOR            PIC S9(11)V99 VALUE 0.
       01  WK-AFTER            PIC S9(12)V99 VALUE 0.
       01  WK-RESULT           PIC X(8) VALUE SPACES.
       01  WK-ACCOUNT          PIC 9(6) VALUE 0.
       01  WK-BALANCE          PIC S9(11)V99 VALUE 0.
       01  TOTALS.
           05  TOT-BEFORE      PIC S9(13)V99 VALUE 0.
           05  TOT-AFTER       PIC S9(13)V99 VALUE 0.
           05  TOT-DEPOSITS    PIC S9(13)V99 VALUE 0.
           05  TOT-WITHDRAWN   PIC S9(13)V99 VALUE 0.
           05  TOT-FEES        PIC S9(9) VALUE 0.
           05  TOT-EXPECTED    PIC S9(13)V99 VALUE 0.
       01  COUNTS.
           05  CNT-TX          PIC 9(7) VALUE 0.
           05  CNT-APPLIED     PIC 9(7) VALUE 0.
           05  CNT-REFUSED     PIC 9(7) VALUE 0.
           05  CNT-INVALID     PIC 9(7) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM LOAD-MASTER
           PERFORM OPEN-THE-DAY
           PERFORM READ-TX
           PERFORM UNTIL TX-END
               PERFORM HANDLE-TX
               PERFORM READ-TX
           END-PERFORM
           PERFORM CLOSE-THE-DAY
           PERFORM WRITE-MASTER
           PERFORM PROVE-THE-BOOKS
           STOP RUN.

      * ---- the master, in ----
       LOAD-MASTER.
           OPEN INPUT OLD-MASTER
           IF NOT OLD-OK
               DISPLAY "LEDGER: CANNOT OPEN THE MASTER: " FS-OLD
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           PERFORM READ-OLD
           PERFORM UNTIL OLD-END
               PERFORM LOAD-ONE
               PERFORM READ-OLD
           END-PERFORM
           CLOSE OLD-MASTER
           IF NOT OLD-OK
               DISPLAY "LEDGER: CANNOT CLOSE THE MASTER: " FS-OLD
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           DISPLAY "ACCOUNTS LOADED " ACCT-COUNT.
       READ-OLD.
           READ OLD-MASTER
           IF NOT OLD-OK AND NOT OLD-END
               DISPLAY "LEDGER: CANNOT READ THE MASTER: " FS-OLD
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF.
      * A master that does not pass, is out of order or is too long is
      * not something to carry on from: the run stops.
       LOAD-ONE.
           VALIDATE OLD-REC
               INVALID
               DISPLAY "LEDGER: A MASTER RECORD IS NOT VALID, AFTER"
                       LAST-NO
                   MOVE 16 TO RETURN-CODE
                   STOP RUN
           END-VALIDATE
           IF OLD-NO NOT > LAST-NO
               DISPLAY "LEDGER: THE MASTER IS OUT OF ORDER AT " OLD-NO
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           IF ACCT-COUNT >= 200
               DISPLAY "LEDGER: MORE THAN 200 ACCOUNTS"
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           ADD 1 TO ACCT-COUNT
           MOVE OLD-NO TO A-NO(ACCT-COUNT) LAST-NO
           MOVE OLD-NAME TO A-NAME(ACCT-COUNT)
           MOVE OLD-BALANCE TO A-BALANCE(ACCT-COUNT)
           MOVE OLD-LIMIT TO A-LIMIT(ACCT-COUNT)
           MOVE OLD-STATUS TO A-STATUS(ACCT-COUNT)
           IF NOT A-ACTIVE(ACCT-COUNT) AND NOT A-FROZEN(ACCT-COUNT)
               AND NOT A-CLOSED(ACCT-COUNT)
               DISPLAY "LEDGER: UNKNOWN STATUS ON ACCOUNT " OLD-NO
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           ADD OLD-BALANCE TO TOT-BEFORE
               ON SIZE ERROR
                   DISPLAY "LEDGER: THE BALANCES DO NOT ADD UP"
                   MOVE 16 TO RETURN-CODE
                   STOP RUN
           END-ADD.

      * ---- the day's files ----
       OPEN-THE-DAY.
           OPEN INPUT TRANSACTIONS
           IF NOT TX-OK
               DISPLAY "LEDGER: CANNOT OPEN TRANSACTIONS: " FS-TX
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           OPEN OUTPUT JOURNAL
           IF NOT JRN-OK
               DISPLAY "LEDGER: CANNOT OPEN THE JOURNAL: " FS-JRN
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           OPEN OUTPUT REJECTS
           IF NOT REJ-OK
               DISPLAY "LEDGER: CANNOT OPEN THE REJECTS: " FS-REJ
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF.
       READ-TX.
           READ TRANSACTIONS
           IF NOT TX-OK AND NOT TX-END
               DISPLAY "LEDGER: CANNOT READ TRANSACTIONS: " FS-TX
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           IF TX-OK
               ADD 1 TO CNT-TX
                   ON SIZE ERROR
                       DISPLAY "LEDGER: TOO MANY TRANSACTIONS"
                       MOVE 16 TO RETURN-CODE
                       STOP RUN
               END-ADD
           END-IF.
       CLOSE-THE-DAY.
           CLOSE TRANSACTIONS
           IF NOT TX-OK
               DISPLAY "LEDGER: CANNOT CLOSE TRANSACTIONS: " FS-TX
               MOVE 16 TO RETURN-CODE
           END-IF
           CLOSE JOURNAL
           IF NOT JRN-OK
               DISPLAY "LEDGER: CANNOT CLOSE THE JOURNAL: " FS-JRN
               MOVE 16 TO RETURN-CODE
           END-IF
           CLOSE REJECTS
           IF NOT REJ-OK
               DISPLAY "LEDGER: CANNOT CLOSE THE REJECTS: " FS-REJ
               MOVE 16 TO RETURN-CODE
           END-IF.

      * ---- one transaction ----
       HANDLE-TX.
           MOVE SPACES TO WK-RESULT
           MOVE 0 TO WK-FEE WK-AMOUNT WK-ACCOUNT WK-BALANCE
           VALIDATE TX-REC
               INVALID
                   PERFORM REFUSE-AS-INVALID
               NOT INVALID
                   EVALUATE TRUE
                       WHEN TX-DEPOSIT
                           PERFORM CHECK-CASH
                       WHEN TX-WITHDRAW
                           PERFORM CHECK-CASH
                       WHEN TX-TRANSFER
                           PERFORM CHECK-MOVE
                       WHEN OTHER
                           PERFORM REFUSE-AS-INVALID
                   END-EVALUATE
           END-VALIDATE.
      * The record as it came goes to the reject file; nothing in it
      * is used. The journal gets a line with no account and no amount.
       REFUSE-AS-INVALID.
           WRITE REJ-REC FROM TX-REC
           IF NOT REJ-OK
               DISPLAY "LEDGER: CANNOT WRITE A REJECT: " FS-REJ
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           ADD 1 TO CNT-INVALID
               ON SIZE ERROR CONTINUE
           END-ADD
           MOVE "INVALID" TO WK-RESULT
           MOVE CNT-TX TO JRN-SEQ TRUNCATED
           MOVE "?" TO JRN-KIND
           PERFORM WRITE-JOURNAL.
       CHECK-CASH.
           VALIDATE TX-CASH
               INVALID
                   PERFORM REFUSE-AS-INVALID
               NOT INVALID
                   MOVE TX-ACCOUNT TO WANTED-NO WK-ACCOUNT
                   MOVE TX-AMOUNT TO WK-AMOUNT
                   MOVE TX-SEQ TO JRN-SEQ
                   MOVE TX-KIND TO JRN-KIND
                   PERFORM FIND-ACCOUNT
                   IF FOUND-AT = 0
                       MOVE "NO ACCT" TO WK-RESULT
                       PERFORM REFUSE-BY-RULE
                   ELSE
                       IF TX-DEPOSIT
                           PERFORM DEPOSIT
                       ELSE
                           PERFORM WITHDRAW
                       END-IF
                   END-IF
           END-VALIDATE.
       CHECK-MOVE.
           VALIDATE TX-MOVE
               INVALID
                   PERFORM REFUSE-AS-INVALID
               NOT INVALID
                   MOVE TX-M-AMOUNT TO WK-AMOUNT
                   MOVE TX-SEQ TO JRN-SEQ
                   MOVE TX-KIND TO JRN-KIND
                   MOVE TX-FROM TO WANTED-NO WK-ACCOUNT
                   PERFORM FIND-ACCOUNT
                   MOVE FOUND-AT TO FROM-AT
                   MOVE TX-TO TO WANTED-NO
                   PERFORM FIND-ACCOUNT
                   MOVE FOUND-AT TO TO-AT
                   IF FROM-AT = 0 OR TO-AT = 0
                       MOVE "NO ACCT" TO WK-RESULT
                       PERFORM REFUSE-BY-RULE
                   ELSE
                       IF FROM-AT = TO-AT
                           MOVE "SAME" TO WK-RESULT
                           PERFORM REFUSE-BY-RULE
                       ELSE
                           PERFORM TRANSFER
                       END-IF
                   END-IF
           END-VALIDATE.
      * The accounts are few: every one in use is looked at in turn.
       FIND-ACCOUNT.
           MOVE 0 TO FOUND-AT
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > ACCT-COUNT OR I > 200
               IF A-NO(I) = WANTED-NO
                   MOVE I TO FOUND-AT
               END-IF
           END-PERFORM.
       DEPOSIT.
           IF FOUND-AT >= 1 AND FOUND-AT <= 200
               IF A-CLOSED(FOUND-AT)
                   MOVE "CLOSED" TO WK-RESULT
                   PERFORM REFUSE-BY-RULE
               ELSE
                   ADD WK-AMOUNT TO A-BALANCE(FOUND-AT)
                       ON SIZE ERROR
                           MOVE "TOO BIG" TO WK-RESULT
                           PERFORM REFUSE-BY-RULE
                       NOT ON SIZE ERROR
                           MOVE A-BALANCE(FOUND-AT) TO WK-BALANCE
                           ADD WK-AMOUNT TO TOT-DEPOSITS
                               ON SIZE ERROR PERFORM TOTALS-FAILED
                           END-ADD
                           PERFORM APPLIED
                   END-ADD
               END-IF
           END-IF.
      * A withdrawal costs 110 below 30,000 and 220 from there up. The
      * balance may go below zero as far as the account's limit.
       WITHDRAW.
           IF WK-AMOUNT < 30000
               MOVE 110 TO WK-FEE
           ELSE
               MOVE 220 TO WK-FEE
           END-IF
           IF FOUND-AT >= 1 AND FOUND-AT <= 200
               MOVE FOUND-AT TO FROM-AT
               PERFORM TAKE-FROM
               IF WK-RESULT = SPACES
                   PERFORM APPLIED
               ELSE
                   PERFORM REFUSE-BY-RULE
               END-IF
           END-IF.
      * A transfer costs 330, taken from the account that pays.
       TRANSFER.
           MOVE 330 TO WK-FEE
           IF FROM-AT >= 1 AND FROM-AT <= 200
               AND TO-AT >= 1 AND TO-AT <= 200
               IF A-CLOSED(TO-AT)
                   MOVE "CLOSED" TO WK-RESULT
                   PERFORM REFUSE-BY-RULE
               ELSE
                   PERFORM TAKE-FROM
                   IF WK-RESULT = SPACES
                       ADD WK-AMOUNT TO A-BALANCE(TO-AT)
                           ON SIZE ERROR
                               DISPLAY "LEDGER: A BALANCE IS TOO LARGE"
                               MOVE 16 TO RETURN-CODE
                               STOP RUN
                       END-ADD
                       ADD WK-AMOUNT TO TOT-DEPOSITS
                           ON SIZE ERROR PERFORM TOTALS-FAILED
                       END-ADD
                       PERFORM APPLIED
                   ELSE
                       PERFORM REFUSE-BY-RULE
                   END-IF
               END-IF
           END-IF.
      * Takes WK-AMOUNT and WK-FEE from the account at FROM-AT, if its
      * status and its limit allow; if not, WK-RESULT says why and the
      * account is left as it was.
       TAKE-FROM.
           MOVE SPACES TO WK-RESULT
           IF FROM-AT >= 1 AND FROM-AT <= 200
               IF NOT A-ACTIVE(FROM-AT)
                   IF A-FROZEN(FROM-AT)
                       MOVE "FROZEN" TO WK-RESULT
                   ELSE
                       MOVE "CLOSED" TO WK-RESULT
                   END-IF
               ELSE
                   COMPUTE WK-NEEDED = WK-AMOUNT + WK-FEE
                   COMPUTE WK-FLOOR = 0 - A-LIMIT(FROM-AT)
                   COMPUTE WK-AFTER = A-BALANCE(FROM-AT) - WK-NEEDED
                   IF WK-AFTER < WK-FLOOR
                       MOVE "NO FUNDS" TO WK-RESULT
                   ELSE
                       SUBTRACT WK-NEEDED FROM A-BALANCE(FROM-AT)
                           ON SIZE ERROR
                               DISPLAY "LEDGER: A BALANCE IS TOO LARGE"
                               MOVE 16 TO RETURN-CODE
                               STOP RUN
                       END-SUBTRACT
                       MOVE A-BALANCE(FROM-AT) TO WK-BALANCE
                       ADD WK-AMOUNT TO TOT-WITHDRAWN
                           ON SIZE ERROR PERFORM TOTALS-FAILED
                       END-ADD
                       ADD WK-FEE TO TOT-FEES
                           ON SIZE ERROR PERFORM TOTALS-FAILED
                       END-ADD
                   END-IF
               END-IF
           END-IF.
       TOTALS-FAILED.
           DISPLAY "LEDGER: A TOTAL IS TOO LARGE"
           MOVE 16 TO RETURN-CODE
           STOP RUN.
       APPLIED.
           MOVE "APPLIED" TO WK-RESULT
           ADD 1 TO CNT-APPLIED
               ON SIZE ERROR CONTINUE
           END-ADD
           PERFORM WRITE-JOURNAL.
       REFUSE-BY-RULE.
           MOVE 0 TO WK-FEE
           ADD 1 TO CNT-REFUSED
               ON SIZE ERROR CONTINUE
           END-ADD
           PERFORM WRITE-JOURNAL.
       WRITE-JOURNAL.
           MOVE SPACE TO JRN-S1 JRN-S2 JRN-S3 JRN-S4 JRN-S5 JRN-S6
           MOVE WK-RESULT TO JRN-RESULT
           MOVE WK-ACCOUNT TO JRN-ACCOUNT
           MOVE WK-AMOUNT TO JRN-AMOUNT
           MOVE WK-FEE TO JRN-FEE
           MOVE WK-BALANCE TO JRN-BALANCE
           WRITE JRN-REC
           IF NOT JRN-OK
               DISPLAY "LEDGER: CANNOT WRITE THE JOURNAL: " FS-JRN
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF.

      * ---- the master, out ----
       WRITE-MASTER.
           OPEN OUTPUT NEW-MASTER
           IF NOT NEW-OK
               DISPLAY "LEDGER: CANNOT OPEN THE NEW MASTER: "
                   FS-NEW
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > ACCT-COUNT OR I > 200
               MOVE A-NO(I) TO NEW-NO
               MOVE A-NAME(I) TO NEW-NAME
               MOVE A-BALANCE(I) TO NEW-BALANCE
               MOVE A-LIMIT(I) TO NEW-LIMIT
               MOVE A-STATUS(I) TO NEW-STATUS
               WRITE NEW-REC
               IF NOT NEW-OK
                   DISPLAY "LEDGER: CANNOT WRITE THE NEW MASTER: "
                       FS-NEW
                   MOVE 16 TO RETURN-CODE
                   STOP RUN
               END-IF
               ADD A-BALANCE(I) TO TOT-AFTER
                   ON SIZE ERROR PERFORM TOTALS-FAILED
               END-ADD
           END-PERFORM
           CLOSE NEW-MASTER
           IF NOT NEW-OK
               DISPLAY "LEDGER: CANNOT CLOSE THE NEW MASTER: "
                   FS-NEW
               MOVE 16 TO RETURN-CODE
           END-IF.

      * ---- the proof ----
       PROVE-THE-BOOKS.
           COMPUTE TOT-EXPECTED =
               TOT-BEFORE + TOT-DEPOSITS - TOT-WITHDRAWN - TOT-FEES
               ON SIZE ERROR PERFORM TOTALS-FAILED
           END-COMPUTE
           DISPLAY "TRANSACTIONS " CNT-TX " APPLIED " CNT-APPLIED
               " REFUSED " CNT-REFUSED " INVALID " CNT-INVALID
           DISPLAY "BEFORE    " TOT-BEFORE
           DISPLAY "DEPOSITS  " TOT-DEPOSITS
           DISPLAY "WITHDRAWN " TOT-WITHDRAWN
           DISPLAY "FEES      " TOT-FEES
           DISPLAY "AFTER     " TOT-AFTER
           IF TOT-AFTER NOT = TOT-EXPECTED
               DISPLAY "LEDGER: THE BOOKS DO NOT BALANCE, EXPECTED "
                   TOT-EXPECTED
               MOVE 8 TO RETURN-CODE
           ELSE
               DISPLAY "THE BOOKS BALANCE"
           END-IF.
