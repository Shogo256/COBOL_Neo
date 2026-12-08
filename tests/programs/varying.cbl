      * SPDX-License-Identifier: AGPL-3.0-only
      * A file of records of varying length: each record is written as
      * long as an item says, from the least to the most the file has.
      * A length the file has not is answered by status 44, and no
      * record is written. Then each record is read back as long as it
      * is, and the one of the most characters rewritten.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. VARYING-RECORDS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT LOG-F ASSIGN TO "log.dat"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  LOG-F
           RECORDING MODE IS V
           RECORD IS VARYING IN SIZE FROM 3 TO 12 CHARACTERS
               DEPENDING ON REC-LEN.
       01  LOG-REC             PIC X(12).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  REC-LEN             PIC 9(4).
       01  SHORT-ONE.
           05  S-KIND          PIC X VALUE "S".
           05  S-ID            PIC 9(3) VALUE 7.
       01  LONG-ONE.
           05  L-KIND          PIC X VALUE "L".
           05  L-ID            PIC 9(3) VALUE 8.
           05  L-AMOUNT        PIC S9(5) COMP-3 VALUE -12345.
           05  L-NAME          PIC X(5) VALUE "NAMED".
       01  K                   PIC 9(2).
       01  LINE-OUT            PIC X(14).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT LOG-F.
           DISPLAY "OPEN " FS.
      * The length, the characters of the record, and WRITE.
           MOVE 4 TO REC-LEN.
           MOVE SHORT-ONE TO LOG-REC(1:REC-LEN).
           WRITE LOG-REC.
           DISPLAY "SHORT " FS.
           MOVE 12 TO REC-LEN.
           MOVE LONG-ONE TO LOG-REC(1:REC-LEN).
           WRITE LOG-REC.
           DISPLAY "LONG " FS.
      * Every length from none to the most.
           MOVE "ABCDEFGHIJKL" TO LOG-REC.
           PERFORM VARYING K FROM 0 BY 1 UNTIL K > 12
               MOVE K TO REC-LEN
               WRITE LOG-REC
               DISPLAY "LENGTH " K " " FS
           END-PERFORM.
      * FROM: all of the record is moved to, and its length written.
           MOVE 5 TO REC-LEN.
           WRITE LOG-REC FROM "xyz".
           DISPLAY "FROM " FS " [" LOG-REC "]".
           CLOSE LOG-F.
           DISPLAY "CLOSE " FS.
      * More records after those that are there.
           OPEN EXTEND LOG-F.
           DISPLAY "EXTEND " FS.
           MOVE 3 TO REC-LEN.
           WRITE LOG-REC FROM "END".
           DISPLAY "LAST " FS " " REC-LEN.
           CLOSE LOG-F.
           DISPLAY "CLOSE " FS.
      * Read back. A record shorter than its description gives "04"
      * under IBM's default VLR(STANDARD) and "00" under GnuCOBOL: both
      * are a record found, as long as REC-LEN says. INTO gets it by a
      * group move, filled out with spaces.
           OPEN INPUT LOG-F.
           DISPLAY "INPUT " FS.
           MOVE 0 TO K.
           PERFORM UNTIL FS NOT = "00" AND FS NOT = "04"
               MOVE ALL "." TO LOG-REC
               READ LOG-F INTO LINE-OUT
                   AT END DISPLAY "AT END " REC-LEN
                   NOT AT END
                       ADD 1 TO K
                       DISPLAY "READ " K " " REC-LEN " ["
                           LOG-REC(1:REC-LEN) "] [" LINE-OUT "]"
               END-READ
           END-PERFORM.
           IF FS = "10" DISPLAY "THE END" ELSE DISPLAY "READ " FS.
           CLOSE LOG-F.
           DISPLAY "CLOSE " FS.
      * Rewritten at the length it has: the record of twelve. (One
      * shorter than its description GnuCOBOL does not rewrite.)
           OPEN I-O LOG-F.
           DISPLAY "I-O " FS.
           PERFORM UNTIL FS NOT = "00" AND FS NOT = "04"
               READ LOG-F
                   AT END DISPLAY "AT END"
                   NOT AT END
                       IF REC-LEN = 12
                           MOVE "abcdefghijkl" TO LOG-REC
                           REWRITE LOG-REC
                           DISPLAY "REWRITE " FS
                       END-IF
               END-READ
           END-PERFORM.
           CLOSE LOG-F.
           DISPLAY "CLOSE " FS.
           STOP RUN.
