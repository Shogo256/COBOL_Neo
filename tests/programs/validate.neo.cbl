      * SPDX-License-Identifier: AGPL-3.0-only
      * UNTRUSTED input and VALIDATE: records with good data, with
      * characters where digits belong, and with values out of range.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. VALIDATING IS NEO PROGRAM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT ORDERS ASSIGN TO "orders.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  ORDERS.
       01  ORDER-REC UNTRUSTED.
           05  O-KIND          PIC X.
           05  O-ID            PIC 9(4) RANGE 1 THRU 8999.
           05  O-QTY           PIC 9(3) RANGE 1 THRU 500.
           05  O-PRICE         PIC 9(3)V99 RANGE 0.01 THRU 999.99.
           05  O-BODY.
               10  O-DISCOUNT  PIC S9(2) RANGE -50 THRU 50.
               10  O-NOTE      PIC X(4).
           05  O-CODE REDEFINES O-BODY DISCRIMINATED BY O-KIND.
               10  O-REGION    PIC 9(2) RANGE 1 THRU 47.
               10  O-BRANCH    PIC 9(4).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
           88  OK              VALUE "00".
           88  AT-END          VALUE "10".
       01  AMOUNT              PIC 9(7)V99.
       01  TOTAL               PIC 9(9)V99 VALUE 0.
       01  GOOD                PIC 9(3) VALUE 0.
       01  BAD                 PIC 9(3) VALUE 0.
       01  PERCENT             PIC S9(3).
       01  REGION-COUNTS.
           05  REGION-COUNT    PIC 9(3) OCCURS 47 TIMES VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT ORDERS
           IF NOT OK
               DISPLAY "CANNOT OPEN " FS
               STOP RUN
           END-IF
           PERFORM READ-ONE
           PERFORM UNTIL AT-END
               PERFORM HANDLE-ONE
               PERFORM READ-ONE
           END-PERFORM
           CLOSE ORDERS
           IF NOT OK
               DISPLAY "CANNOT CLOSE " FS
           END-IF
           DISPLAY "GOOD " GOOD " BAD " BAD " TOTAL " TOTAL
           DISPLAY "REGION 13 " REGION-COUNT(13) " REGION 47 "
               REGION-COUNT(47)
           STOP RUN.
       READ-ONE.
           READ ORDERS
           IF NOT OK AND NOT AT-END
               DISPLAY "CANNOT READ " FS
               STOP RUN
           END-IF.
       HANDLE-ONE.
           VALIDATE ORDER-REC
               INVALID
                   ADD 1 TO BAD ON SIZE ERROR CONTINUE END-ADD
                   DISPLAY "REJECTED [" ORDER-REC "]"
               NOT INVALID
                   COMPUTE AMOUNT = O-QTY * O-PRICE
                   EVALUATE O-KIND
                       WHEN "D" PERFORM WITH-DISCOUNT
                       WHEN "R" PERFORM WITH-REGION
                       WHEN OTHER
                           DISPLAY "UNKNOWN KIND " O-KIND
                   END-EVALUATE
           END-VALIDATE.
       WITH-DISCOUNT.
           IF O-KIND = "D"
               VALIDATE O-BODY
                   INVALID
                       ADD 1 TO BAD ON SIZE ERROR CONTINUE END-ADD
                       DISPLAY "BAD DISCOUNT [" O-BODY "]"
                   NOT INVALID
                       COMPUTE PERCENT = 100 - O-DISCOUNT
                       COMPUTE AMOUNT ROUNDED = AMOUNT * PERCENT / 100
                           ON SIZE ERROR DISPLAY "AMOUNT TOO LARGE"
                           NOT ON SIZE ERROR PERFORM ACCEPT-ONE
                       END-COMPUTE
               END-VALIDATE
           END-IF.
      * No test of O-KIND here: this is performed only from the branch
      * of the EVALUATE above that has tested it.
       WITH-REGION.
           VALIDATE O-CODE
               INVALID
                   ADD 1 TO BAD ON SIZE ERROR CONTINUE END-ADD
                   DISPLAY "BAD REGION [" O-CODE "]"
               NOT INVALID
                   ADD 1 TO REGION-COUNT(O-REGION)
                       ON SIZE ERROR CONTINUE
                   END-ADD
                   PERFORM ACCEPT-ONE
           END-VALIDATE.
       ACCEPT-ONE.
           ADD 1 TO GOOD ON SIZE ERROR CONTINUE END-ADD
           ADD AMOUNT TO TOTAL ON SIZE ERROR CONTINUE END-ADD
           DISPLAY "ACCEPTED " AMOUNT.
