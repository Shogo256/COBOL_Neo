       IDENTIFICATION DIVISION.
       PROGRAM-ID. ZEROSLASH.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  E1 PIC ZZ/ZZ/ZZ.
       01  E2 PIC ZZ0ZZ9.
       01  E3 PIC **/**9.
       01  E4 PIC ZZ,ZZ9.
       01  E5 PIC ZZBZZ9.
       01  E6 PIC --/--9.
       01  E7 PIC $$0$$9.
       PROCEDURE DIVISION.
           MOVE 123 TO E1 E2 E3 E4 E5 E6 E7.
           DISPLAY "1: ZZ/ZZ/ZZ  123     [" E1 "]".
           DISPLAY "2: ZZ0ZZ9    123     [" E2 "]".
           DISPLAY "3: **/**9    123     [" E3 "]".
           DISPLAY "4: ZZ,ZZ9    123     [" E4 "]".
           DISPLAY "5: ZZBZZ9    123     [" E5 "]".
           DISPLAY "6: --/--9    123     [" E6 "]".
           DISPLAY "7: $$0$$9    123     [" E7 "]".
           MOVE 123456 TO E1.
           MOVE 12345 TO E2.
           DISPLAY "8: ZZ/ZZ/ZZ  123456  [" E1 "]".
           DISPLAY "9: ZZ0ZZ9    12345   [" E2 "]".
           STOP RUN.
