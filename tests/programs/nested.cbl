       IDENTIFICATION DIVISION.
       PROGRAM-ID. NESTED.
      * A statement closed by its END- word just before a NOT phrase:
      * the phrase belongs to the statement around it.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT EMPTY-F ASSIGN TO "nested-empty.dat"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS ST.
           SELECT ONE-F ASSIGN TO "nested-one.dat"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  EMPTY-F.
       01  EMPTY-REC           PIC X(4).
       FD  ONE-F.
       01  ONE-REC             PIC X(4).
       WORKING-STORAGE SECTION.
       01  ST                  PIC XX.
       01  A                   PIC 9 VALUE 9.
       01  B                   PIC 9 VALUE 1.
       01  C                   PIC 9 VALUE 8.
       PROCEDURE DIVISION.
       MAIN-PARA.
           ADD 5 TO A
               ON SIZE ERROR
                   ADD 1 TO B END-ADD
               NOT ON SIZE ERROR
                   DISPLAY "ADD: NOT ON SIZE ERROR"
           END-ADD.
           COMPUTE A = A + 5
               ON SIZE ERROR
                   COMPUTE B = B + 1 END-COMPUTE
               NOT ON SIZE ERROR
                   DISPLAY "COMPUTE: NOT ON SIZE ERROR"
           END-COMPUTE.
           MULTIPLY 5 BY A
               ON SIZE ERROR
                   SUBTRACT 1 FROM C END-SUBTRACT
               NOT ON SIZE ERROR
                   DISPLAY "MULTIPLY: NOT ON SIZE ERROR"
           END-MULTIPLY.
           DIVIDE 0 INTO A
               ON SIZE ERROR
                   MULTIPLY 1 BY B END-MULTIPLY
               NOT ON SIZE ERROR
                   DISPLAY "DIVIDE: NOT ON SIZE ERROR"
           END-DIVIDE.
           ADD 5 TO A
               ON SIZE ERROR
                   DIVIDE 1 INTO C END-DIVIDE
               NOT ON SIZE ERROR
                   DISPLAY "ADD: NOT ON SIZE ERROR"
           END-ADD.
           SUBTRACT 1 FROM A
               ON SIZE ERROR
                   DISPLAY "SUBTRACT: ON SIZE ERROR"
               NOT ON SIZE ERROR
                   MULTIPLY 9 BY B
                       ON SIZE ERROR CONTINUE
                   END-MULTIPLY
           END-SUBTRACT.
           DISPLAY "A " A " B " B " C " C.
           OPEN OUTPUT EMPTY-F. CLOSE EMPTY-F.
           OPEN OUTPUT ONE-F. MOVE "ONE" TO ONE-REC. WRITE ONE-REC.
           CLOSE ONE-F.
           OPEN INPUT EMPTY-F. OPEN INPUT ONE-F.
           READ EMPTY-F
               AT END
                   READ ONE-F END-READ
               NOT AT END
                   DISPLAY "READ: NOT AT END"
           END-READ.
           DISPLAY "READ " ST " " ONE-REC.
           CLOSE EMPTY-F. CLOSE ONE-F.
           STOP RUN.
