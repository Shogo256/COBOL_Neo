      * SPDX-License-Identifier: AGPL-3.0-only
      * CLEARING: the middle of a larger system. It stands between the
      * banks' own systems, which send it payment instructions, and the
      * settlement system, which moves the money. It is one program,
      * with three inputs and four outputs.
      *
      * In:  the banks taking part, with the most each may owe;
      *      the table of fees;
      *      the day's instructions: payments, and returns of payments.
      * Out: an advice for each instruction, saying what became of it;
      *      the instructions that could not be read, as they came;
      *      what each bank pays or receives when all is set against
      *      all (the settlement file, for the settlement system);
      *      what each pair of banks owes one way, set against the
      *      other way.
      *
      * A payment is refused if a bank is unknown or suspended, or if
      * it would take the sender past what it may owe. A payment of
      * the first priority that is past the limit is not refused but
      * held, and tried once more when everything else is in: money
      * received in the meantime may have made room. A return undoes a
      * payment accepted earlier in the day; the fee is kept.
      *
      * At the end the positions are proved three ways before anything
      * is handed on: what was sent is what was received; the table of
      * who sent what to whom adds up to the same; and what the banks
      * pay, less what they receive, is the fees.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CLEARING IS NEO PROGRAM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT BANK-FILE ASSIGN TO "banks.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-BANK.
           SELECT TIER-FILE ASSIGN TO "tiers.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-TIER.
           SELECT INSTRUCTIONS ASSIGN TO "instructions.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-INS.
           SELECT ADVICES ASSIGN TO "advices.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-ADV.
           SELECT REJECTS ASSIGN TO "rejects.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-REJ.
           SELECT SETTLEMENT ASSIGN TO "settlement.dat"
               FILE STATUS IS FS-SET.
           SELECT BILATERAL ASSIGN TO "bilateral.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS-BIL.
       DATA DIVISION.
       FILE SECTION.
       FD  BANK-FILE.
       01  BANK-REC UNTRUSTED.
           05  BK-CODE         PIC 9(4) RANGE 1 THRU 9999.
           05  BK-NAME         PIC X(10).
           05  BK-STATUS       PIC X.
           05  BK-CAP          PIC 9(11).
       FD  TIER-FILE.
       01  TIER-REC UNTRUSTED.
           05  TI-UPTO         PIC 9(11) RANGE 1 THRU 99999999999.
           05  TI-RATE         PIC 9V9(5) RANGE 0 THRU 0.01000.
           05  TI-MIN          PIC 9(5).
           05  TI-MAX          PIC 9(7).
       FD  INSTRUCTIONS.
       01  INS-REC UNTRUSTED.
           05  INS-KIND        PIC X.
               88  INS-PAYMENT VALUE "P".
               88  INS-RETURN  VALUE "R".
           05  INS-SEQ         PIC 9(7) RANGE 1 THRU 9999999.
           05  INS-PAY.
               10  PAY-FROM    PIC 9(4) RANGE 1 THRU 9999.
               10  PAY-TO      PIC 9(4) RANGE 1 THRU 9999.
               10  PAY-AMOUNT  PIC 9(11) RANGE 1 THRU 99999999999.
               10  PAY-PRIORITY PIC 9 RANGE 1 THRU 3.
               10  PAY-REF     PIC X(8).
           05  INS-RET REDEFINES INS-PAY DISCRIMINATED BY INS-KIND.
               10  RET-ORIGINAL PIC 9(7) RANGE 1 THRU 9999999.
               10  RET-REASON  PIC X(4).
               10  FILLER      PIC X(17).
       FD  ADVICES.
       01  ADV-REC.
           05  ADV-SEQ         PIC 9(7).
           05  ADV-S1          PIC X.
           05  ADV-KIND        PIC X.
           05  ADV-S2          PIC X.
           05  ADV-RESULT      PIC X(6).
           05  ADV-S3          PIC X.
           05  ADV-FROM        PIC 9(4).
           05  ADV-S4          PIC X.
           05  ADV-TO          PIC 9(4).
           05  ADV-S5          PIC X.
           05  ADV-AMOUNT      PIC 9(11).
           05  ADV-S6          PIC X.
           05  ADV-FEE         PIC 9(7).
       FD  REJECTS.
       01  REJ-REC             PIC X(36).
       FD  SETTLEMENT
           RECORD CONTAINS 32 CHARACTERS.
       01  SET-REC.
           05  SET-CODE        PIC 9(4).
           05  SET-NAME        PIC X(10).
           05  SET-DIRECTION   PIC X.
           05  SET-AMOUNT      PIC 9(13) COMP-3.
           05  SET-FEES        PIC 9(9) COMP-3.
           05  SET-SENT        PIC 9(5).
       FD  BILATERAL.
       01  BIL-REC.
           05  BIL-PAYER       PIC 9(4).
           05  BIL-S1          PIC X.
           05  BIL-RECEIVER    PIC 9(4).
           05  BIL-S2          PIC X.
           05  BIL-AMOUNT      PIC 9(13).
       WORKING-STORAGE SECTION.
       01  FS-BANK            PIC XX VALUE SPACES.
           88  BANK-OK         VALUE "00".
           88  BANK-END        VALUE "10".
       01  FS-TIER            PIC XX VALUE SPACES.
           88  TIER-OK         VALUE "00".
           88  TIER-END        VALUE "10".
       01  FS-INS             PIC XX VALUE SPACES.
           88  INS-OK          VALUE "00".
           88  INS-END         VALUE "10".
       01  FS-ADV             PIC XX VALUE SPACES.
           88  ADV-OK          VALUE "00".
       01  FS-REJ             PIC XX VALUE SPACES.
           88  REJ-OK          VALUE "00".
       01  FS-SET             PIC XX VALUE SPACES.
           88  SET-OK          VALUE "00".
       01  FS-BIL             PIC XX VALUE SPACES.
           88  BIL-OK          VALUE "00".

      * The banks, in ascending order of code. For each: what it has
      * sent and received today, the fees it owes, how many payments.
       01  BANK-COUNT          PIC 9(2) VALUE 0.
       01  BANKS.
           05  BANK OCCURS 30 TIMES.
               10  B-CODE      PIC 9(4) VALUE 0.
               10  B-NAME      PIC X(10) VALUE SPACES.
               10  B-STATUS    PIC X VALUE "S".
                   88  B-ACTIVE    VALUE "A".
                   88  B-SUSPENDED VALUE "S".
               10  B-CAP       PIC 9(11) VALUE 0.
               10  B-OUT       PIC S9(13) COMP-3 VALUE 0.
               10  B-IN        PIC S9(13) COMP-3 VALUE 0.
               10  B-FEES      PIC 9(9) COMP-3 VALUE 0.
               10  B-SENT      PIC 9(5) VALUE 0.
      * Who has sent how much to whom: the row is the sender.
       01  GROSS.
           05  GROSS-ROW OCCURS 30 TIMES.
               10  G           PIC S9(13) COMP-3 OCCURS 30 TIMES
                               VALUE 0.
      * The fee for an amount is its rate, within a least and a most,
      * in the first tier whose upper bound the amount does not pass.
       01  TIER-COUNT          PIC 9 VALUE 0.
       01  TIERS.
           05  TIER OCCURS 8 TIMES.
               10  TR-UPTO     PIC 9(11) VALUE 0.
               10  TR-RATE     PIC 9V9(5) VALUE 0.
               10  TR-MIN      PIC 9(5) VALUE 0.
               10  TR-MAX      PIC 9(7) VALUE 0.
      * Every payment accepted, so that a return can find it.
       01  LOG-COUNT           PIC 9(3) VALUE 0.
       01  PAYMENT-LOG.
           05  LG OCCURS 500 TIMES.
               10  LG-SEQ      PIC 9(7) VALUE 0.
               10  LG-FROM     PIC 9(2) VALUE 0.
               10  LG-TO       PIC 9(2) VALUE 0.
               10  LG-AMOUNT   PIC 9(11) VALUE 0.
               10  LG-STATE    PIC X VALUE SPACE.
                   88  LG-LIVE     VALUE "L".
                   88  LG-RETURNED VALUE "R".
      * Payments of the first priority waiting for room.
       01  HELD-COUNT          PIC 9(2) VALUE 0.
       01  HELD-PAYMENTS.
           05  HD OCCURS 50 TIMES.
               10  HD-SEQ      PIC 9(7) VALUE 0.
               10  HD-FROM     PIC 9(2) VALUE 0.
               10  HD-TO       PIC 9(2) VALUE 0.
               10  HD-AMOUNT   PIC 9(11) VALUE 0.
               10  HD-FEE      PIC 9(7) VALUE 0.

       01  I                   PIC 9(2) VALUE 0.
       01  J                   PIC 9(2) VALUE 0.
       01  J-START             PIC 9(2) VALUE 0.
       01  L                   PIC 9(3) VALUE 0.
       01  H                   PIC 9(2) VALUE 0.
       01  T                   PIC 9 VALUE 0.
       01  LAST-CODE           PIC 9(4) VALUE 0.
       01  LAST-UPTO           PIC 9(11) VALUE 0.
       01  WANTED-CODE         PIC 9(4) VALUE 0.
       01  FOUND-AT            PIC 9(2) VALUE 0.
       01  W-SEQ               PIC 9(7) VALUE 0.
       01  W-KIND              PIC X VALUE SPACE.
       01  W-FROM              PIC 9(2) VALUE 0.
       01  W-TO                PIC 9(2) VALUE 0.
       01  W-AMOUNT            PIC 9(11) VALUE 0.
       01  W-FEE               PIC 9(7) VALUE 0.
       01  W-TIER              PIC 9 VALUE 0.
       01  W-LOG-AT            PIC 9(3) VALUE 0.
       01  W-POSITION          PIC S9(14) VALUE 0.
       01  W-NET               PIC S9(14) VALUE 0.
       01  W-DIFFERENCE        PIC S9(14) VALUE 0.
       01  W-RESULT            PIC X(6) VALUE SPACES.
       01  W-FROM-CODE         PIC 9(4) VALUE 0.
       01  W-TO-CODE           PIC 9(4) VALUE 0.
       01  COUNTS.
           05  CNT-READ        PIC 9(7) VALUE 0.
           05  CNT-ACCEPTED    PIC 9(7) VALUE 0.
           05  CNT-LATE        PIC 9(7) VALUE 0.
           05  CNT-RETURNED    PIC 9(7) VALUE 0.
           05  CNT-REFUSED     PIC 9(7) VALUE 0.
           05  CNT-INVALID     PIC 9(7) VALUE 0.
           05  CNT-PAIRS       PIC 9(7) VALUE 0.
       01  TOTALS.
           05  TOT-OUT         PIC S9(15) VALUE 0.
           05  TOT-IN          PIC S9(15) VALUE 0.
           05  TOT-MATRIX      PIC S9(15) VALUE 0.
           05  TOT-FEES        PIC S9(15) VALUE 0.
           05  TOT-NET         PIC S9(15) VALUE 0.
           05  TOT-BILATERAL   PIC S9(15) VALUE 0.
           05  TOT-CHECK       PIC S9(15) VALUE 0.
       01  PROOF-FAILED        PIC X VALUE "N".
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM LOAD-BANKS
           PERFORM LOAD-TIERS
           PERFORM OPEN-THE-DAY
           PERFORM READ-INSTRUCTION
           PERFORM UNTIL INS-END
               PERFORM HANDLE-INSTRUCTION
               PERFORM READ-INSTRUCTION
           END-PERFORM
           PERFORM RETRY-HELD
           PERFORM CLOSE-THE-DAY
           PERFORM PROVE-POSITIONS
           IF PROOF-FAILED = "Y"
               DISPLAY "CLEARING: NOTHING IS HANDED ON"
               MOVE 8 TO RETURN-CODE
               STOP RUN
           END-IF
           PERFORM WRITE-SETTLEMENT
           PERFORM WRITE-BILATERAL
           PERFORM SHOW-THE-DAY
           IF CNT-INVALID > 0
               MOVE 4 TO RETURN-CODE
           END-IF
           STOP RUN.

      * ---- what cannot be gone on from ----
       FATAL-FILE.
           DISPLAY "CLEARING: A FILE FAILED: " FS-BANK FS-TIER FS-INS
               FS-ADV FS-REJ FS-SET FS-BIL
           MOVE 16 TO RETURN-CODE
           STOP RUN.
       FATAL-TOTAL.
           DISPLAY "CLEARING: A TOTAL IS TOO LARGE"
           MOVE 16 TO RETURN-CODE
           STOP RUN.
       FATAL-SETUP.
           DISPLAY "CLEARING: THE BANKS OR THE FEES ARE NOT IN ORDER"
           MOVE 16 TO RETURN-CODE
           STOP RUN.

      * ---- the banks ----
       LOAD-BANKS.
           OPEN INPUT BANK-FILE
           IF NOT BANK-OK PERFORM FATAL-FILE END-IF
           PERFORM READ-BANK
           PERFORM UNTIL BANK-END
               PERFORM LOAD-BANK
               PERFORM READ-BANK
           END-PERFORM
           CLOSE BANK-FILE
           IF NOT BANK-OK PERFORM FATAL-FILE END-IF
           IF BANK-COUNT < 2 PERFORM FATAL-SETUP END-IF
           DISPLAY "BANKS " BANK-COUNT.
       READ-BANK.
           READ BANK-FILE
           IF NOT BANK-OK AND NOT BANK-END PERFORM FATAL-FILE END-IF.
       LOAD-BANK.
           VALIDATE BANK-REC
               INVALID PERFORM FATAL-SETUP
           END-VALIDATE
           IF BK-CODE NOT > LAST-CODE PERFORM FATAL-SETUP END-IF
           IF BK-STATUS NOT = "A" AND BK-STATUS NOT = "S"
               PERFORM FATAL-SETUP
           END-IF
           IF BANK-COUNT >= 30 PERFORM FATAL-SETUP END-IF
           ADD 1 TO BANK-COUNT
           MOVE BK-CODE TO B-CODE(BANK-COUNT) LAST-CODE
           MOVE BK-NAME TO B-NAME(BANK-COUNT)
           MOVE BK-STATUS TO B-STATUS(BANK-COUNT)
           MOVE BK-CAP TO B-CAP(BANK-COUNT).

      * ---- the fees ----
       LOAD-TIERS.
           OPEN INPUT TIER-FILE
           IF NOT TIER-OK PERFORM FATAL-FILE END-IF
           PERFORM READ-TIER
           PERFORM UNTIL TIER-END
               PERFORM LOAD-TIER
               PERFORM READ-TIER
           END-PERFORM
           CLOSE TIER-FILE
           IF NOT TIER-OK PERFORM FATAL-FILE END-IF
      * The last tier has to take every amount there can be.
           IF LAST-UPTO NOT = 99999999999 PERFORM FATAL-SETUP END-IF
           DISPLAY "TIERS " TIER-COUNT.
       READ-TIER.
           READ TIER-FILE
           IF NOT TIER-OK AND NOT TIER-END PERFORM FATAL-FILE END-IF.
       LOAD-TIER.
           VALIDATE TIER-REC
               INVALID PERFORM FATAL-SETUP
           END-VALIDATE
           IF TI-UPTO NOT > LAST-UPTO PERFORM FATAL-SETUP END-IF
           IF TI-MIN > TI-MAX PERFORM FATAL-SETUP END-IF
           IF TIER-COUNT >= 8 PERFORM FATAL-SETUP END-IF
           ADD 1 TO TIER-COUNT
           MOVE TI-UPTO TO TR-UPTO(TIER-COUNT) LAST-UPTO
           MOVE TI-RATE TO TR-RATE(TIER-COUNT)
           MOVE TI-MIN TO TR-MIN(TIER-COUNT)
           MOVE TI-MAX TO TR-MAX(TIER-COUNT).

      * ---- the day's files ----
       OPEN-THE-DAY.
           OPEN INPUT INSTRUCTIONS
           IF NOT INS-OK PERFORM FATAL-FILE END-IF
           OPEN OUTPUT ADVICES
           IF NOT ADV-OK PERFORM FATAL-FILE END-IF
           OPEN OUTPUT REJECTS
           IF NOT REJ-OK PERFORM FATAL-FILE END-IF.
       READ-INSTRUCTION.
           READ INSTRUCTIONS
           IF NOT INS-OK AND NOT INS-END PERFORM FATAL-FILE END-IF
           IF INS-OK
               ADD 1 TO CNT-READ
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
           END-IF.
       CLOSE-THE-DAY.
           CLOSE INSTRUCTIONS
           IF NOT INS-OK PERFORM FATAL-FILE END-IF
           CLOSE ADVICES
           IF NOT ADV-OK PERFORM FATAL-FILE END-IF
           CLOSE REJECTS
           IF NOT REJ-OK PERFORM FATAL-FILE END-IF.

      * ---- one instruction ----
       HANDLE-INSTRUCTION.
           MOVE SPACES TO W-RESULT
           MOVE 0 TO W-SEQ W-FROM W-TO W-AMOUNT W-FEE W-FROM-CODE
               W-TO-CODE
           MOVE "?" TO W-KIND
           VALIDATE INS-REC
               INVALID
                   PERFORM TURN-AWAY
               NOT INVALID
                   MOVE INS-SEQ TO W-SEQ
                   EVALUATE TRUE
                       WHEN INS-PAYMENT
                           MOVE "P" TO W-KIND
                           PERFORM CHECK-PAYMENT
                       WHEN INS-RETURN
                           MOVE "R" TO W-KIND
                           PERFORM CHECK-RETURN
                       WHEN OTHER
                           PERFORM TURN-AWAY
                   END-EVALUATE
           END-VALIDATE.
      * What cannot be read goes out as it came, and is counted.
       TURN-AWAY.
           WRITE REJ-REC FROM INS-REC
           IF NOT REJ-OK PERFORM FATAL-FILE END-IF
           ADD 1 TO CNT-INVALID
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           MOVE "BAD" TO W-RESULT
           PERFORM WRITE-ADVICE.
       CHECK-PAYMENT.
           VALIDATE INS-PAY
               INVALID
                   PERFORM TURN-AWAY
               NOT INVALID
                   MOVE PAY-AMOUNT TO W-AMOUNT
                   MOVE PAY-FROM TO WANTED-CODE W-FROM-CODE
                   PERFORM FIND-BANK
                   MOVE FOUND-AT TO W-FROM
                   MOVE PAY-TO TO WANTED-CODE W-TO-CODE
                   PERFORM FIND-BANK
                   MOVE FOUND-AT TO W-TO
                   EVALUATE TRUE
                       WHEN W-FROM = 0 OR W-TO = 0
                           MOVE "NOBANK" TO W-RESULT
                           PERFORM REFUSE
                       WHEN W-FROM = W-TO
                           MOVE "SELF" TO W-RESULT
                           PERFORM REFUSE
                       WHEN OTHER
                           PERFORM FEE-FOR-AMOUNT
                           IF PAY-PRIORITY = 1
                               PERFORM PLACE-OR-HOLD
                           ELSE
                               PERFORM PLACE-OR-REFUSE
                           END-IF
                   END-EVALUATE
           END-VALIDATE.
       FIND-BANK.
           MOVE 0 TO FOUND-AT
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > BANK-COUNT OR I > 30
               IF B-CODE(I) = WANTED-CODE
                   MOVE I TO FOUND-AT
               END-IF
           END-PERFORM.
      * The rate of the first tier the amount fits, rounded to the
      * yen, halves upward, and then kept within the tier's least and
      * most. A fee too large for its item is past the most anyway.
       FEE-FOR-AMOUNT.
           MOVE 0 TO W-TIER
           PERFORM VARYING T FROM 1 BY 1 UNTIL T > TIER-COUNT OR T > 8
               IF W-TIER = 0 AND W-AMOUNT <= TR-UPTO(T)
                   MOVE T TO W-TIER
               END-IF
           END-PERFORM
           IF W-TIER < 1 OR W-TIER > 8 PERFORM FATAL-SETUP END-IF
           COMPUTE W-FEE ROUNDED = W-AMOUNT * TR-RATE(W-TIER)
               ON SIZE ERROR MOVE TR-MAX(W-TIER) TO W-FEE
           END-COMPUTE
           IF W-FEE < TR-MIN(W-TIER)
               MOVE TR-MIN(W-TIER) TO W-FEE
           END-IF
           IF W-FEE > TR-MAX(W-TIER)
               MOVE TR-MAX(W-TIER) TO W-FEE
           END-IF.
      * What the sender would owe with this payment and its fee: what
      * it has sent and the fees on that, less what it has received.
       POSITION-WITH-THIS.
           IF W-FROM >= 1 AND W-FROM <= 30
               COMPUTE W-POSITION = B-OUT(W-FROM) + B-FEES(W-FROM)
                   + W-AMOUNT + W-FEE - B-IN(W-FROM)
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-COMPUTE
           ELSE
               PERFORM FATAL-SETUP
           END-IF.
       SUSPENDED-OR-NOT.
           MOVE SPACES TO W-RESULT
           IF W-FROM >= 1 AND W-FROM <= 30 AND W-TO >= 1 AND W-TO <= 30
               IF B-SUSPENDED(W-FROM) OR B-SUSPENDED(W-TO)
                   MOVE "SUSP" TO W-RESULT
               END-IF
           ELSE
               PERFORM FATAL-SETUP
           END-IF.
       PLACE-OR-REFUSE.
           PERFORM SUSPENDED-OR-NOT
           IF W-RESULT = SPACES
               PERFORM POSITION-WITH-THIS
               IF W-FROM >= 1 AND W-FROM <= 30
                   IF W-POSITION > B-CAP(W-FROM)
                       MOVE "CAP" TO W-RESULT
                   END-IF
               END-IF
           END-IF
           IF W-RESULT = SPACES
               MOVE "OK" TO W-RESULT
               PERFORM PLACE
               ADD 1 TO CNT-ACCEPTED
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               PERFORM WRITE-ADVICE
           ELSE
               PERFORM REFUSE
           END-IF.
       PLACE-OR-HOLD.
           PERFORM SUSPENDED-OR-NOT
           IF W-RESULT = SPACES
               PERFORM POSITION-WITH-THIS
               IF W-FROM >= 1 AND W-FROM <= 30
                   IF W-POSITION > B-CAP(W-FROM)
                       MOVE "HELD" TO W-RESULT
                   END-IF
               END-IF
           END-IF
           EVALUATE W-RESULT
               WHEN SPACES
                   MOVE "OK" TO W-RESULT
                   PERFORM PLACE
                   ADD 1 TO CNT-ACCEPTED
                       ON SIZE ERROR PERFORM FATAL-TOTAL
                   END-ADD
                   PERFORM WRITE-ADVICE
               WHEN "HELD"
                   IF HELD-COUNT >= 50
                       MOVE "CAP" TO W-RESULT
                       PERFORM REFUSE
                   ELSE
                       ADD 1 TO HELD-COUNT
                       MOVE W-SEQ TO HD-SEQ(HELD-COUNT)
                       MOVE W-FROM TO HD-FROM(HELD-COUNT)
                       MOVE W-TO TO HD-TO(HELD-COUNT)
                       MOVE W-AMOUNT TO HD-AMOUNT(HELD-COUNT)
                       MOVE W-FEE TO HD-FEE(HELD-COUNT)
                       PERFORM WRITE-ADVICE
                   END-IF
               WHEN OTHER
                   PERFORM REFUSE
           END-EVALUATE.
      * The payment is entered: in the sender's and the receiver's
      * totals, in the table of who sent what to whom, and in the log.
       PLACE.
           IF W-FROM < 1 OR W-FROM > 30 OR W-TO < 1 OR W-TO > 30
               PERFORM FATAL-SETUP
           END-IF
           IF LOG-COUNT >= 500
               DISPLAY "CLEARING: MORE THAN 500 PAYMENTS IN A DAY"
               MOVE 16 TO RETURN-CODE
               STOP RUN
           END-IF
           ADD W-AMOUNT TO B-OUT(W-FROM)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD W-AMOUNT TO B-IN(W-TO)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD W-AMOUNT TO G(W-FROM, W-TO)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD W-FEE TO B-FEES(W-FROM)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD 1 TO B-SENT(W-FROM)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD 1 TO LOG-COUNT
           MOVE W-SEQ TO LG-SEQ(LOG-COUNT)
           MOVE W-FROM TO LG-FROM(LOG-COUNT)
           MOVE W-TO TO LG-TO(LOG-COUNT)
           MOVE W-AMOUNT TO LG-AMOUNT(LOG-COUNT)
           SET LG-LIVE(LOG-COUNT) TO TRUE.
       REFUSE.
           MOVE 0 TO W-FEE
           ADD 1 TO CNT-REFUSED
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           PERFORM WRITE-ADVICE.

      * ---- a return ----
       CHECK-RETURN.
           VALIDATE INS-RET
               INVALID
                   PERFORM TURN-AWAY
               NOT INVALID
                   MOVE 0 TO W-LOG-AT
                   PERFORM VARYING L FROM 1 BY 1
                       UNTIL L > LOG-COUNT OR L > 500
                       IF LG-SEQ(L) = RET-ORIGINAL
                           MOVE L TO W-LOG-AT
                       END-IF
                   END-PERFORM
                   IF W-LOG-AT < 1 OR W-LOG-AT > 500
                       MOVE "NOORIG" TO W-RESULT
                       PERFORM REFUSE
                   ELSE
                       IF LG-RETURNED(W-LOG-AT)
                           MOVE "TWICE" TO W-RESULT
                           PERFORM REFUSE
                       ELSE
                           PERFORM UNDO-PAYMENT
                       END-IF
                   END-IF
           END-VALIDATE.
      * The payment at W-LOG-AT is taken out again. The fee stays.
       UNDO-PAYMENT.
           IF W-LOG-AT < 1 OR W-LOG-AT > 500
               PERFORM FATAL-SETUP
           END-IF
           MOVE LG-FROM(W-LOG-AT) TO W-FROM
           MOVE LG-TO(W-LOG-AT) TO W-TO
           MOVE LG-AMOUNT(W-LOG-AT) TO W-AMOUNT
           IF W-FROM < 1 OR W-FROM > 30 OR W-TO < 1 OR W-TO > 30
               PERFORM FATAL-SETUP
           END-IF
           MOVE B-CODE(W-FROM) TO W-FROM-CODE
           MOVE B-CODE(W-TO) TO W-TO-CODE
           SUBTRACT W-AMOUNT FROM B-OUT(W-FROM)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-SUBTRACT
           SUBTRACT W-AMOUNT FROM B-IN(W-TO)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-SUBTRACT
           SUBTRACT W-AMOUNT FROM G(W-FROM, W-TO)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-SUBTRACT
           SET LG-RETURNED(W-LOG-AT) TO TRUE
           MOVE "RETURN" TO W-RESULT
           ADD 1 TO CNT-RETURNED
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           PERFORM WRITE-ADVICE.

      * ---- the payments that waited ----
       RETRY-HELD.
           PERFORM VARYING H FROM 1 BY 1 UNTIL H > HELD-COUNT OR H > 50
               MOVE "P" TO W-KIND
               MOVE HD-SEQ(H) TO W-SEQ
               MOVE HD-FROM(H) TO W-FROM
               MOVE HD-TO(H) TO W-TO
               MOVE HD-AMOUNT(H) TO W-AMOUNT
               MOVE HD-FEE(H) TO W-FEE
               PERFORM RETRY-ONE
           END-PERFORM.
       RETRY-ONE.
           IF W-FROM < 1 OR W-FROM > 30 OR W-TO < 1 OR W-TO > 30
               PERFORM FATAL-SETUP
           END-IF
           MOVE B-CODE(W-FROM) TO W-FROM-CODE
           MOVE B-CODE(W-TO) TO W-TO-CODE
           PERFORM POSITION-WITH-THIS
           IF W-POSITION > B-CAP(W-FROM)
               MOVE "CAP" TO W-RESULT
               PERFORM REFUSE
           ELSE
               MOVE "LATE" TO W-RESULT
               PERFORM PLACE
               ADD 1 TO CNT-LATE
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               PERFORM WRITE-ADVICE
           END-IF.
       WRITE-ADVICE.
           MOVE SPACE TO ADV-S1 ADV-S2 ADV-S3 ADV-S4 ADV-S5 ADV-S6
           MOVE W-SEQ TO ADV-SEQ
           MOVE W-KIND TO ADV-KIND
           MOVE W-RESULT TO ADV-RESULT
           MOVE W-FROM-CODE TO ADV-FROM
           MOVE W-TO-CODE TO ADV-TO
           MOVE W-AMOUNT TO ADV-AMOUNT
           MOVE W-FEE TO ADV-FEE
           WRITE ADV-REC
           IF NOT ADV-OK PERFORM FATAL-FILE END-IF.

      * ---- the proof ----
       PROVE-POSITIONS.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > BANK-COUNT OR I > 30
               ADD B-OUT(I) TO TOT-OUT
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               ADD B-IN(I) TO TOT-IN
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               ADD B-FEES(I) TO TOT-FEES
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               COMPUTE W-NET = B-IN(I) - B-OUT(I) - B-FEES(I)
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-COMPUTE
               ADD W-NET TO TOT-NET
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-ADD
               PERFORM VARYING J FROM 1 BY 1 UNTIL J > 30
                   ADD G(I, J) TO TOT-MATRIX
                       ON SIZE ERROR PERFORM FATAL-TOTAL
                   END-ADD
               END-PERFORM
           END-PERFORM
           COMPUTE TOT-CHECK = TOT-NET + TOT-FEES
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-COMPUTE
           IF TOT-OUT NOT = TOT-IN
               DISPLAY "CLEARING: SENT AND RECEIVED DIFFER"
               MOVE "Y" TO PROOF-FAILED
           END-IF
           IF TOT-MATRIX NOT = TOT-OUT
               DISPLAY "CLEARING: THE TABLE AND THE TOTALS DIFFER"
               MOVE "Y" TO PROOF-FAILED
           END-IF
           IF TOT-CHECK NOT = 0
               DISPLAY "CLEARING: NET POSITIONS AND FEES DO NOT CANCEL"
               MOVE "Y" TO PROOF-FAILED
           END-IF.

      * ---- what is handed on ----
       WRITE-SETTLEMENT.
           OPEN OUTPUT SETTLEMENT
           IF NOT SET-OK PERFORM FATAL-FILE END-IF
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > BANK-COUNT OR I > 30
               MOVE B-CODE(I) TO SET-CODE
               MOVE B-NAME(I) TO SET-NAME
               MOVE B-FEES(I) TO SET-FEES
               MOVE B-SENT(I) TO SET-SENT
               COMPUTE W-NET = B-IN(I) - B-OUT(I) - B-FEES(I)
                   ON SIZE ERROR PERFORM FATAL-TOTAL
               END-COMPUTE
               EVALUATE TRUE
                   WHEN W-NET > 0
                       MOVE "R" TO SET-DIRECTION
                       MOVE W-NET TO SET-AMOUNT TRUNCATED
                   WHEN W-NET < 0
                       MOVE "P" TO SET-DIRECTION
                       COMPUTE SET-AMOUNT TRUNCATED = 0 - W-NET
                   WHEN OTHER
                       MOVE "N" TO SET-DIRECTION
                       MOVE 0 TO SET-AMOUNT
               END-EVALUATE
               WRITE SET-REC
               IF NOT SET-OK PERFORM FATAL-FILE END-IF
           END-PERFORM
           CLOSE SETTLEMENT
           IF NOT SET-OK PERFORM FATAL-FILE END-IF.
      * For each pair of banks, what one sent the other set against
      * what came back: one line where something is left to pay.
       WRITE-BILATERAL.
           OPEN OUTPUT BILATERAL
           IF NOT BIL-OK PERFORM FATAL-FILE END-IF
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > BANK-COUNT OR I > 30
               COMPUTE J-START = I + 1
               PERFORM VARYING J FROM J-START BY 1
                   UNTIL J > BANK-COUNT OR J > 30
                   PERFORM ONE-PAIR
               END-PERFORM
           END-PERFORM
           CLOSE BILATERAL
           IF NOT BIL-OK PERFORM FATAL-FILE END-IF.
       ONE-PAIR.
           IF I < 1 OR I > 30 OR J < 1 OR J > 30
               PERFORM FATAL-SETUP
           END-IF
           COMPUTE W-DIFFERENCE = G(I, J) - G(J, I)
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-COMPUTE
           MOVE SPACE TO BIL-S1 BIL-S2
           EVALUATE TRUE
               WHEN W-DIFFERENCE > 0
                   MOVE B-CODE(I) TO BIL-PAYER
                   MOVE B-CODE(J) TO BIL-RECEIVER
                   MOVE W-DIFFERENCE TO BIL-AMOUNT TRUNCATED
                   PERFORM WRITE-PAIR
               WHEN W-DIFFERENCE < 0
                   MOVE B-CODE(J) TO BIL-PAYER
                   MOVE B-CODE(I) TO BIL-RECEIVER
                   COMPUTE BIL-AMOUNT TRUNCATED = 0 - W-DIFFERENCE
                   PERFORM WRITE-PAIR
               WHEN OTHER
                   CONTINUE
           END-EVALUATE.
       WRITE-PAIR.
           WRITE BIL-REC
           IF NOT BIL-OK PERFORM FATAL-FILE END-IF
           ADD 1 TO CNT-PAIRS
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD
           ADD BIL-AMOUNT TO TOT-BILATERAL
               ON SIZE ERROR PERFORM FATAL-TOTAL
           END-ADD.
       SHOW-THE-DAY.
           DISPLAY "READ " CNT-READ " ACCEPTED " CNT-ACCEPTED " LATE "
               CNT-LATE
           DISPLAY "RETURNED " CNT-RETURNED " REFUSED " CNT-REFUSED
               " INVALID " CNT-INVALID
           DISPLAY "SENT      " TOT-OUT
           DISPLAY "FEES      " TOT-FEES
           DISPLAY "PAIRS " CNT-PAIRS " OWING " TOT-BILATERAL
           DISPLAY "THE POSITIONS PROVE".
