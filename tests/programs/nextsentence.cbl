       IDENTIFICATION DIVISION.
       PROGRAM-ID. NEXTS.
      * NEXT SENTENCE goes on after the next period, out of the loop
      * and of what else it stands in; and FUNCTION MOD.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  I PIC 9(2) VALUE 0.
       01  N PIC 9(2) VALUE 7.
       01  M PIC S9(2) VALUE -5.
       01  R PIC S9(3).
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 9
               IF I < 4
                   CONTINUE
               ELSE
                   NEXT SENTENCE
               END-IF
               DISPLAY "IN THE LOOP " I
           END-PERFORM
           DISPLAY "AFTER THE LOOP, IN THE SENTENCE".
           DISPLAY "AFTER THE PERIOD " I.
           IF I = 4 NEXT SENTENCE ELSE DISPLAY "NOT 4" END-IF
           DISPLAY "SAME SENTENCE".
           IF I = 5 DISPLAY "FIVE" ELSE NEXT SENTENCE.
           DISPLAY "NEXT".
           PERFORM P1.
           COMPUTE R = FUNCTION MOD(11, 5). DISPLAY "11 5 " R.
           COMPUTE R = FUNCTION MOD(-11, 5). DISPLAY "-11 5 " R.
           COMPUTE R = FUNCTION MOD(11, -5). DISPLAY "11 -5 " R.
           COMPUTE R = FUNCTION MOD(-11, -5). DISPLAY "-11 -5 " R.
           COMPUTE R = FUNCTION MOD(N, M) + 100. DISPLAY "N M " R.
           IF FUNCTION MOD(N, 2) = 1 DISPLAY "ODD" END-IF.
           IF FUNCTION MOD(I 2) = 0 DISPLAY "EVEN" END-IF.
           STOP RUN.
       P1.
           IF N = 7 NEXT SENTENCE END-IF
           DISPLAY "P1 SAME SENTENCE".
           DISPLAY "P1 NEXT SENTENCE".
