      * SPDX-License-Identifier: AGPL-3.0-only
      * LINE SEQUENTIAL files: write, read back to the end, READ INTO
      * and WRITE FROM, and the FILE STATUS of what goes wrong.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. FILES-LINE.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT NOTES ASSIGN TO "notes.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
           SELECT ORDERS ASSIGN TO "orders.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               ACCESS MODE IS SEQUENTIAL
               FILE STATUS IS FS-2.
           SELECT MISSING ASSIGN TO "no-such-file.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  NOTES.
       01  NOTE-LINE           PIC X(20).
       FD  ORDERS.
       01  ORDER-LINE.
           05  O-ID            PIC 9(4).
           05  FILLER          PIC X.
           05  O-QTY           PIC 9(3).
           05  FILLER          PIC X.
           05  O-NAME          PIC X(8).
       FD  MISSING.
       01  MISSING-LINE        PIC X(10).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  FS-2                PIC 99.
           88  ORDERS-OK       VALUE 00.
           88  ORDERS-END      VALUE 10.
       01  WS-ORDER.
           05  W-ID            PIC 9(4).
           05  FILLER          PIC X.
           05  W-QTY           PIC 9(3).
           05  FILLER          PIC X.
           05  W-NAME          PIC X(8).
       01  WS-TEXT             PIC X(20) VALUE "FROM WORKING STORAGE".
       01  TOTAL               PIC 9(6) VALUE 0.
       01  LINES-READ          PIC 9(3) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT NOTES
           DISPLAY "OPEN OUTPUT        " FS
           MOVE "FIRST LINE" TO NOTE-LINE
           WRITE NOTE-LINE
           DISPLAY "WRITE              " FS
           WRITE NOTE-LINE FROM WS-TEXT
           MOVE SPACES TO NOTE-LINE
           WRITE NOTE-LINE
           MOVE "   INDENTED" TO NOTE-LINE
           WRITE NOTE-LINE
           OPEN OUTPUT NOTES
           DISPLAY "OPEN WHEN OPEN     " FS
           READ NOTES
           DISPLAY "READ FROM OUTPUT   " FS
           CLOSE NOTES
           DISPLAY "CLOSE              " FS
           CLOSE NOTES
           DISPLAY "CLOSE WHEN CLOSED  " FS
           WRITE NOTE-LINE
           DISPLAY "WRITE WHEN CLOSED  " FS
           READ NOTES
           DISPLAY "READ WHEN CLOSED   " FS
           OPEN INPUT MISSING
           DISPLAY "OPEN MISSING       " FS
           OPEN INPUT NOTES
           MOVE "X" TO NOTE-LINE
           WRITE NOTE-LINE
           DISPLAY "WRITE TO INPUT     " FS
           READ NOTES
           PERFORM UNTIL FS NOT = "00"
               ADD 1 TO LINES-READ
               DISPLAY "[" NOTE-LINE "]"
               READ NOTES
                   AT END DISPLAY "END OF NOTES"
                   NOT AT END DISPLAY "ANOTHER LINE"
               END-READ
           END-PERFORM
           DISPLAY "AT THE END         " FS " AFTER " LINES-READ
           READ NOTES
           DISPLAY "READ PAST THE END  " FS
           CLOSE NOTES
           OPEN EXTEND NOTES
           MOVE "ADDED LATER" TO NOTE-LINE
           WRITE NOTE-LINE
           CLOSE NOTES
           DISPLAY "EXTEND             " FS.
       ORDERS-PARA.
           OPEN INPUT ORDERS
           IF NOT ORDERS-OK
               DISPLAY "NO ORDERS " FS-2
               STOP RUN
           END-IF
           PERFORM READ-ORDER
           PERFORM UNTIL ORDERS-END
               ADD W-QTY TO TOTAL
               DISPLAY W-ID " " W-NAME " " W-QTY " " TOTAL
               PERFORM READ-ORDER
           END-PERFORM
           CLOSE ORDERS
           DISPLAY "ORDERS CLOSED " FS-2 " TOTAL " TOTAL
           STOP RUN.
       READ-ORDER.
           READ ORDERS INTO WS-ORDER
           IF NOT ORDERS-OK AND NOT ORDERS-END
               DISPLAY "READ FAILED " FS-2
               STOP RUN
           END-IF.
