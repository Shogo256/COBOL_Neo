      * SPDX-License-Identifier: AGPL-3.0-only
      * Hexadecimal notation for alphanumeric literals, X"C1C2": the
      * bytes written, wherever an alphanumeric literal may stand.
      * Every byte from 00 to FF is displayed, compared with the one
      * before it, and written to a file and read back.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. HEXLITERALS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT BYTES-F ASSIGN TO "bytes.dat"
               FILE STATUS IS FS.
           SELECT LINES-F ASSIGN TO "lines.txt"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  BYTES-F.
       01  BYTES-REC           PIC X(16).
       FD  LINES-F.
       01  LINES-REC           PIC X(16).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
      * Both quotation marks, and digits in either case.
       01  EVERY-BYTE.
           05  FILLER          PIC X(16) VALUE
               X"000102030405060708090A0B0C0D0E0F".
           05  FILLER          PIC X(16) VALUE
               X'101112131415161718191A1B1C1D1E1F'.
           05  FILLER          PIC X(16) VALUE
               X"202122232425262728292a2b2c2d2e2f".
           05  FILLER          PIC X(16) VALUE
               x'303132333435363738393a3b3c3d3e3f'.
           05  FILLER          PIC X(16) VALUE
               X"404142434445464748494A4B4C4D4E4F".
           05  FILLER          PIC X(16) VALUE
               X'505152535455565758595A5B5C5D5E5F'.
           05  FILLER          PIC X(16) VALUE
               X"606162636465666768696a6b6c6d6e6f".
           05  FILLER          PIC X(16) VALUE
               x'707172737475767778797a7b7c7d7e7f'.
           05  FILLER          PIC X(16) VALUE
               X"808182838485868788898A8B8C8D8E8F".
           05  FILLER          PIC X(16) VALUE
               X'909192939495969798999A9B9C9D9E9F'.
           05  FILLER          PIC X(16) VALUE
               X"a0a1a2a3a4a5a6a7a8a9aaabacadaeaf".
           05  FILLER          PIC X(16) VALUE
               x'B0B1B2B3B4B5B6B7b8b9babbbcbdbebf'.
           05  FILLER          PIC X(16) VALUE
               X"C0C1C2C3C4C5C6C7C8C9CACBCCCDCECF".
           05  FILLER          PIC X(16) VALUE
               X'D0D1D2D3D4D5D6D7D8D9DADBDCDDDEDF'.
           05  FILLER          PIC X(16) VALUE
               X"e0e1e2e3e4e5e6e7e8e9eaebecedeeef".
           05  FILLER          PIC X(16) VALUE
               x'F0F1F2F3F4F5F6F7f8f9fafbfcfdfeff'.
       01  ROWS REDEFINES EVERY-BYTE.
           05  ROW             PIC X(16) OCCURS 16 TIMES.
       01  I                   PIC 9(3).
       01  RISING              PIC 9(3) VALUE 0.
       01  A                   PIC X(4) VALUE X"41424344".
       01  B                   PIC X(4) VALUE X'6162'.
       01  C                   PIC X(2) VALUE x"0d0a".
       01  D                   PIC X(3) VALUE X"00FF80".
       01  E                   PIC X(3).
           88  E-ABC           VALUE X"414243".
           88  E-DIGIT         VALUE X"30" THRU X"39".
       01  F                   PIC X(6) VALUE ALL X"4142".
       01  K                   PIC X VALUE X"0A".
           88  K-LF            VALUE X"0A".
           88  K-CONTROL       VALUE X"00" THRU X"1F".
           88  K-HIGH          VALUE X"80" THRU X"FF".
       01  N                   PIC 9(3).
       01  G                   PIC X(10).
       01  P                   PIC 99.
       01  ED                  PIC ZZ9.99 VALUE X"2A2A2A2A2A2A".
       01  GRP.
           05  G1              PIC X(2) VALUE X"4142".
           05  G2              PIC 9(2) VALUE 12.
      * 160 characters, the most a literal has: 320 digits, continued.
       01  LONG-ONE            PIC X(160) VALUE X"2122232425262728292A2B
      -    "2C2D2E2F303132333435363738393A3B3C3D3E3F40414243444546474849
      -    "4A4B4C4D4E4F505152535455565758595A5B5C5D5E5F6061626364656667
      -    "68696A6B6C6D6E6F707172737475767778797A7B7C7D7E21222324252627
      -    "28292A2B2C2D2E2F303132333435363738393A3B3C3D3E3F404142434445
      -    "464748494A4B4C4D4E4F505152535455565758595A5B5C5D5E5F606162".
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY "[" A "][" B "][" C "][" D "][" F "]".
           DISPLAY X"4849" X"21" x'4a4B'.
           DISPLAY "[" ED "]".
           DISPLAY LONG-ONE.
      * Every byte, and each above the one before it.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 16
               DISPLAY "<" ROW(I) ">"
           END-PERFORM.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 255
               IF EVERY-BYTE(I:1) < EVERY-BYTE(I + 1:1)
                   ADD 1 TO RISING
               END-IF
           END-PERFORM.
           DISPLAY "RISING " RISING.
      * Compared: with items, with literals in characters, with
      * figurative constants, the shorter filled out with spaces.
           MOVE X"414243" TO E.
           IF E-ABC DISPLAY "E-ABC" END-IF.
           IF E = "ABC" DISPLAY "E = ABC" END-IF.
           IF E = X"414243" DISPLAY "E = X" END-IF.
           IF E NOT = X"414244" DISPLAY "E NOT = X" END-IF.
           MOVE "5" TO E.
           IF E-DIGIT DISPLAY "E-DIGIT" END-IF.
           IF A = X"41424344" DISPLAY "A = 4 BYTES" END-IF.
           MOVE "A" TO A.
           IF A = X"41" DISPLAY "A = 1 BYTE" END-IF.
           IF A = X"4120202020" DISPLAY "A = 5 BYTES" END-IF.
           IF A < X"4100"
               DISPLAY "A < 4100"
           ELSE
               DISPLAY "A >= 4100"
           END-IF.
           IF D > X"00FF7F" DISPLAY "D > 00FF7F" END-IF.
           IF D < "A" DISPLAY "D < A" END-IF.
           IF D(2:1) > "z" DISPLAY "FF > z" END-IF.
           IF D(2:1) = HIGH-VALUE DISPLAY "FF = HIGH-VALUE" END-IF.
           IF D(1:1) = LOW-VALUE DISPLAY "00 = LOW-VALUE" END-IF.
           IF D(3:1) > X"7F" AND D(3:1) < X"81"
               DISPLAY "80 BETWEEN"
           END-IF.
           IF GRP = X"41423132" DISPLAY "GRP = X" END-IF.
      * Moved: to a number (digits only), to items longer and
      * shorter, to a group, and as ALL.
           MOVE X"313233" TO N.
           DISPLAY "N " N.
           IF N = X"313233" DISPLAY "N = X" END-IF.
           MOVE X"4142" TO G.
           DISPLAY "[" G "]".
           MOVE X"4142434445464748494A4B4C" TO G.
           DISPLAY "[" G "]".
           MOVE ALL X"2A2B" TO G.
           DISPLAY "[" G "]".
           MOVE X"5859" TO GRP.
           DISPLAY "[" GRP "]".
      * STRING: a sending field and a delimiter.
           MOVE SPACES TO G.
           MOVE 1 TO P.
           STRING X"4142" "CD" X"00" "EF" DELIMITED BY SIZE
               INTO G WITH POINTER P.
           DISPLAY "[" G "] " P.
           MOVE SPACES TO G.
           STRING "AB,CD" DELIMITED BY X"2C" INTO G.
           DISPLAY "[" G "]".
           MOVE SPACES TO G.
           STRING X"41FF42FF43" DELIMITED BY X"FF43" INTO G.
           DISPLAY "[" G "]".
      * EVALUATE and level-88 names.
           EVALUATE K
               WHEN X"0D" DISPLAY "CR"
               WHEN X"0A" DISPLAY "LF"
               WHEN OTHER DISPLAY "OTHER"
           END-EVALUATE.
           EVALUATE K
               WHEN X"00" THRU X"1F" DISPLAY "CONTROL"
               WHEN OTHER DISPLAY "OTHER"
           END-EVALUATE.
           IF K-LF AND K-CONTROL DISPLAY "K-LF K-CONTROL" END-IF.
           SET K-HIGH TO TRUE.
           IF K = X"80" DISPLAY "SET TO 80" END-IF.
           MOVE X"FF" TO K.
           IF K-HIGH AND K = HIGH-VALUE DISPLAY "FF HIGH" END-IF.
           MOVE X"7F" TO K.
           IF NOT K-HIGH DISPLAY "7F NOT HIGH" END-IF.
      * Every byte into a file of records, and back.
           OPEN OUTPUT BYTES-F.
           IF FS NOT = "00" DISPLAY "OPEN " FS END-IF.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 16
               WRITE BYTES-REC FROM ROW(I)
               IF FS NOT = "00" DISPLAY "WRITE " FS END-IF
           END-PERFORM.
           WRITE BYTES-REC FROM X"FFFEFD".
           IF FS NOT = X"3030" DISPLAY "WRITE " FS END-IF.
           CLOSE BYTES-F.
           IF FS NOT = "00" DISPLAY "CLOSE " FS END-IF.
           OPEN INPUT BYTES-F.
           IF FS NOT = "00" DISPLAY "OPEN " FS END-IF.
           MOVE 0 TO RISING.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 16
               READ BYTES-F
               IF FS = "00" AND BYTES-REC = ROW(I)
                   ADD 1 TO RISING
               END-IF
           END-PERFORM.
           DISPLAY "READ BACK " RISING.
           READ BYTES-F.
           IF FS = "00" AND BYTES-REC = X"FFFEFD"
               DISPLAY "AND THE LAST"
           END-IF.
           CLOSE BYTES-F.
           IF FS NOT = "00" DISPLAY "CLOSE " FS END-IF.
      * A line of a text file, with bytes above the letters in it.
           OPEN OUTPUT LINES-F.
           IF FS NOT = "00" DISPLAY "OPEN " FS END-IF.
           MOVE X"41E942FF7E7F80209F" TO LINES-REC.
           WRITE LINES-REC.
           DISPLAY "LINE " FS.
           CLOSE LINES-F.
           IF FS NOT = "00" DISPLAY "CLOSE " FS END-IF.
           STOP RUN.
