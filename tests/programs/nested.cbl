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
           SELECT IDX-F ASSIGN TO "prog-nested.idx"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS RANDOM
               RECORD KEY IS X-KEY
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  EMPTY-F.
       01  EMPTY-REC           PIC X(4).
       FD  ONE-F.
       01  ONE-REC             PIC X(4).
       FD  IDX-F.
       01  IDX-REC.
           05  X-KEY           PIC X(2).
           05  X-REST          PIC X(2).
       WORKING-STORAGE SECTION.
       01  ST                  PIC XX.
       01  A                   PIC 9 VALUE 9.
       01  B                   PIC 9 VALUE 1.
       01  OUT                 PIC X(2).
       01  W                   PIC X(4).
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
           SUBTRACT 1 FROM A
               ON SIZE ERROR
                   DISPLAY "SUBTRACT: ON SIZE ERROR"
               NOT ON SIZE ERROR
                   MULTIPLY 9 BY B
                       ON SIZE ERROR CONTINUE
                   END-MULTIPLY
           END-SUBTRACT.
           DISPLAY "A " A " B " B.
           CALL "NOSUCH"
               ON EXCEPTION
                   DISPLAY "CALL: ON EXCEPTION"
               NOT ON EXCEPTION
                   DISPLAY "CALL: NOT ON EXCEPTION"
           END-CALL.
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
           OPEN OUTPUT IDX-F. CLOSE IDX-F.
           OPEN I-O IDX-F.
           MOVE "K1" TO X-KEY.
           READ IDX-F
               INVALID KEY
                   MOVE "r1" TO X-REST
                   WRITE IDX-REC END-WRITE
               NOT INVALID KEY
                   DISPLAY "READ BY KEY: NOT INVALID KEY"
           END-READ.
           DISPLAY "WRITE " ST.
           MOVE "K2" TO X-KEY.
           DELETE IDX-F
               INVALID KEY
                   MOVE "K1" TO X-KEY
                   REWRITE IDX-REC END-REWRITE
               NOT INVALID KEY
                   DISPLAY "DELETE: NOT INVALID KEY"
           END-DELETE.
           DISPLAY "REWRITE " ST.
           MOVE "K9" TO X-KEY.
           READ IDX-F
               INVALID KEY
                   MOVE "K1" TO X-KEY
                   DELETE IDX-F END-DELETE
               NOT INVALID KEY
                   DISPLAY "READ BY KEY: NOT INVALID KEY"
           END-READ.
           DISPLAY "DELETE " ST.
           CLOSE IDX-F.
           STRING "abc" DELIMITED BY SIZE INTO OUT
               ON OVERFLOW
                   STRING "z" DELIMITED BY SIZE INTO W END-STRING
               NOT ON OVERFLOW
                   DISPLAY "STRING: NOT ON OVERFLOW"
           END-STRING.
           STOP RUN.
