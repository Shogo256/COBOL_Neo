      * SPDX-License-Identifier: AGPL-3.0-only
      * Fixed-length records with packed fields: written, read back,
      * rewritten in place under OPEN I-O, and extended.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. FILES-RECORD.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT ACCOUNTS ASSIGN TO "accounts.dat"
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  ACCOUNTS
           RECORD CONTAINS 16 CHARACTERS
           BLOCK CONTAINS 0 RECORDS
           LABEL RECORDS ARE STANDARD
           RECORDING MODE IS F
           DATA RECORD IS ACCOUNT-REC.
       01  ACCOUNT-REC.
           05  ACC-NO          PIC 9(4).
           05  ACC-BALANCE     PIC S9(7)V99 COMP-3.
           05  ACC-RATE        PIC SV9(3) COMP-3.
           05  ACC-NAME        PIC X(5).
       01  ACCOUNT-RAW         PIC X(16).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
           88  OK              VALUE "00".
           88  AT-END          VALUE "10".
       01  I                   PIC 9(2).
       01  INTEREST            PIC S9(7)V99 COMP-3.
       01  SUM-BALANCES        PIC S9(9)V99 VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT ACCOUNTS
           PERFORM CHECK-STATUS
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5
               COMPUTE ACC-NO = 1000 + I
               COMPUTE ACC-BALANCE = (I - 3) * 1234.56
               COMPUTE ACC-RATE = I * 0.0125
               MOVE "ACC" TO ACC-NAME
               WRITE ACCOUNT-REC
               PERFORM CHECK-STATUS
           END-PERFORM
           CLOSE ACCOUNTS
           PERFORM CHECK-STATUS
           REWRITE ACCOUNT-REC
           DISPLAY "REWRITE WHEN CLOSED " FS
           OPEN INPUT ACCOUNTS
           PERFORM CHECK-STATUS
           READ ACCOUNTS
           REWRITE ACCOUNT-REC
           DISPLAY "REWRITE TO INPUT    " FS
           CLOSE ACCOUNTS
           OPEN I-O ACCOUNTS
           PERFORM CHECK-STATUS
           REWRITE ACCOUNT-REC
           DISPLAY "REWRITE BEFORE READ " FS
           READ ACCOUNTS
           PERFORM UNTIL AT-END
               COMPUTE INTEREST ROUNDED = ACC-BALANCE * ACC-RATE
               ADD INTEREST TO ACC-BALANCE
                   ON SIZE ERROR DISPLAY "BALANCE TOO LARGE"
               END-ADD
               MOVE "PAID " TO ACC-NAME
               REWRITE ACCOUNT-REC
               PERFORM CHECK-STATUS
               READ ACCOUNTS
           END-PERFORM
           CLOSE ACCOUNTS
           OPEN EXTEND ACCOUNTS
           PERFORM CHECK-STATUS
           MOVE "9999EXTENDED!!!!" TO ACCOUNT-RAW
           MOVE 0 TO ACC-BALANCE
           MOVE 0.999 TO ACC-RATE
           WRITE ACCOUNT-REC
           CLOSE ACCOUNTS
           OPEN INPUT ACCOUNTS
           READ ACCOUNTS
           PERFORM UNTIL NOT OK
               ADD ACC-BALANCE TO SUM-BALANCES
               DISPLAY ACC-NO " " ACC-BALANCE " " ACC-RATE " ["
                   ACC-NAME "]"
               READ ACCOUNTS
           END-PERFORM
           DISPLAY "LAST STATUS " FS " SUM " SUM-BALANCES
           CLOSE ACCOUNTS
           STOP RUN.
       CHECK-STATUS.
           IF NOT OK
               DISPLAY "UNEXPECTED STATUS " FS
               STOP RUN
           END-IF.
