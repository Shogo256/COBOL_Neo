       IDENTIFICATION DIVISION.
       PROGRAM-ID. REWKEY.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO "rewkey.dat"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS SEQUENTIAL
               RECORD KEY IS F-KEY
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  F.
       01  F-REC.
           05  F-KEY PIC 99.
           05  F-VAL PIC X(3).
       WORKING-STORAGE SECTION.
       01  ST PIC XX.
       PROCEDURE DIVISION.
           OPEN OUTPUT F.
           MOVE 10 TO F-KEY. MOVE "TEN" TO F-VAL. WRITE F-REC.
           MOVE 30 TO F-KEY. MOVE "THR" TO F-VAL. WRITE F-REC.
           CLOSE F.
           OPEN I-O F.
           READ F.
           DISPLAY "1: READ     " ST " " F-REC.
           MOVE 20 TO F-KEY.
           REWRITE F-REC
               INVALID KEY
                   DISPLAY "2: REWRITE  " ST " INVALID KEY"
               NOT INVALID KEY
                   DISPLAY "2: REWRITE  " ST " NOT INVALID KEY"
           END-REWRITE.
           CLOSE F.
           OPEN INPUT F.
           PERFORM UNTIL ST NOT = "00"
               READ F
                   AT END CONTINUE
                   NOT AT END DISPLAY "3: IN FILE  " F-REC
               END-READ
           END-PERFORM.
           CLOSE F.
           STOP RUN.
