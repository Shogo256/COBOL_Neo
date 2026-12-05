       IDENTIFICATION DIVISION.
       PROGRAM-ID. SAMENAME IS NEO PROGRAM.
      * Two items of one name in an UNTRUSTED record, told apart by the
      * groups they are in: VALIDATE names each by its group.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  REC UNTRUSTED.
           05  FIRST-HALF.
               10  AMOUNT      PIC 9(3).
           05  SECOND-HALF.
               10  AMOUNT      PIC 9(3).
           05  FILLER.
               10  TAIL-DIGIT  PIC 9.
       01  ELSEWHERE.
           05  AMOUNT          PIC 9(3) VALUE 7.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE "123456X" TO REC.
           PERFORM LOOK.
           MOVE "12345X7" TO REC.
           PERFORM LOOK.
           MOVE "1234567" TO REC.
           PERFORM LOOK.
           DISPLAY AMOUNT OF ELSEWHERE.
           STOP RUN.
       LOOK.
           VALIDATE REC
               INVALID
                   DISPLAY "INVALID"
               NOT INVALID
                   DISPLAY "VALID " AMOUNT OF FIRST-HALF
                       " " AMOUNT OF SECOND-HALF " " TAIL-DIGIT
           END-VALIDATE.
