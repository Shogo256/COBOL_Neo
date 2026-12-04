      * SPDX-License-Identifier: AGPL-3.0-only
      * Control: every PERFORM, GO TO and ALTER, EVALUATE in its forms,
      * conditions written in full and abbreviated, sentences ended by
      * a period, and control falling from one paragraph into the next.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CONTROL-FLOW.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       77  I                   PIC 9(2) VALUE 0.
       77  J                   PIC S9(2) VALUE 0.
       77  N                   PIC 9(3) VALUE 0.
       77  TIMES-N             PIC 9 VALUE 3.
       77  KIND                PIC X VALUE "B".
       77  PASS                PIC 9 VALUE 0.
       PROCEDURE DIVISION.
       START-PARA.
           PERFORM COUNT-PARA
           PERFORM COUNT-PARA 4 TIMES
           PERFORM COUNT-PARA TIMES-N TIMES
           DISPLAY "COUNTED " N
           PERFORM COUNT-PARA THRU SHOW-PARA
           PERFORM COUNT-PARA UNTIL N > 20
           DISPLAY "UNTIL " N
           PERFORM COUNT-PARA WITH TEST AFTER UNTIL N > 0
           DISPLAY "TEST AFTER " N
           PERFORM SHOW-PARA VARYING I FROM 1 BY 3 UNTIL I > 10
           PERFORM VARYING J FROM 2 BY -1 UNTIL J < -2
               DISPLAY "J " J
           END-PERFORM
           PERFORM WITH TEST AFTER VARYING I FROM 5 BY 1 UNTIL I >= 6
               DISPLAY "AFTER " I
           END-PERFORM
           PERFORM 2 TIMES
               PERFORM VARYING I FROM 1 BY 1 UNTIL I > 2
                   ADD I TO N
               END-PERFORM
           END-PERFORM
           DISPLAY "NESTED " N
           PERFORM UNTIL N < 100
               DISPLAY "NOT REACHED"
           END-PERFORM.
       EVALUATE-PARA.
           EVALUATE KIND
               WHEN "A" DISPLAY "KIND A"
               WHEN "B"
               WHEN "C" DISPLAY "KIND B OR C"
               WHEN OTHER DISPLAY "KIND OTHER"
           END-EVALUATE
           EVALUATE N
               WHEN 0 THRU 9 DISPLAY "ONE DIGIT"
               WHEN NOT 10 THRU 50 DISPLAY "OUTSIDE 10 TO 50"
               WHEN ANY DISPLAY "10 TO 50"
           END-EVALUATE
           EVALUATE TRUE
               WHEN N > 100 DISPLAY "OVER 100"
               WHEN N > 10 AND KIND = "B" DISPLAY "OVER 10 AND B"
               WHEN OTHER DISPLAY "NEITHER"
           END-EVALUATE
           EVALUATE FALSE
               WHEN N > 100 DISPLAY "NOT OVER 100"
               WHEN OTHER DISPLAY "OVER 100 AFTER ALL"
           END-EVALUATE
           EVALUATE N + 1
               WHEN 1 DISPLAY "WAS ZERO"
           END-EVALUATE.
       CONDITION-PARA.
           IF N = 26 OR 27 OR 28 DISPLAY "26, 27 OR 28".
           IF N > 20 AND < 30 DISPLAY "IN THE TWENTIES".
           IF N NOT = 1 AND NOT = 2 DISPLAY "NEITHER 1 NOR 2".
           IF KIND = "A" OR "B" AND N > 5 DISPLAY "A, OR B AND OVER 5".
           IF (N > 5 OR KIND = "Z") AND NOT (KIND = "A")
               DISPLAY "PARENTHESES".
           IF (N + 4) / 2 > 10 DISPLAY "ARITHMETIC IN PARENTHESES".
           IF N IS GREATER THAN OR EQUAL TO 26
               AND N IS LESS THAN 99
               AND KIND IS NOT EQUAL TO "A"
               DISPLAY "WORDS FOR OPERATORS".
           IF N < 5
               DISPLAY "SMALL"
           ELSE IF N < 50
               DISPLAY "MIDDLE"
           ELSE
               DISPLAY "LARGE".
           IF KIND = "B" THEN
               IF N > 99
                   DISPLAY "B, LARGE"
               ELSE
                   DISPLAY "B, NOT LARGE"
               END-IF
           END-IF.
       GO-PARA.
           ADD 1 TO PASS
           IF PASS < 3
               DISPLAY "AROUND " PASS
               GO TO GO-PARA.
           ALTER SWITCH-PARA TO PROCEED TO SECOND-PARA
           GO TO SWITCH-PARA.
       SWITCH-PARA.
           GO TO FIRST-PARA.
       FIRST-PARA.
           DISPLAY "FIRST (NOT REACHED)".
       SECOND-PARA.
           DISPLAY "SECOND, BY ALTER"
           PERFORM EMPTY-PARA
           PERFORM EXIT-PARA
           GO TO END-PARA.
       COUNT-PARA.
           ADD 1 TO N.
       SHOW-PARA.
           DISPLAY "SHOW " I " " N.
       EMPTY-PARA.
       EXIT-PARA.
           EXIT.
       END-PARA.
           CONTINUE
           DISPLAY "FALLING INTO THE LAST PARAGRAPH".
       LAST-PARA.
           DISPLAY "DONE"
           GOBACK.
