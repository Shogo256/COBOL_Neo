      * SPDX-License-Identifier: AGPL-3.0-only
      * OCCURS DEPENDING ON: a table of as many occurrences as its
      * object says, and groups that are as long as that makes them.
      * LENGTH OF, as what a MOVE moves to a number. Level-88 names on
      * a group.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. VARYING-TABLES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
      * A string that carries its length: the object stands before
      * the table, in the same record.
       01  VSTRING.
           05  V-LEN           PIC S9(4) BINARY.
           05  V-TEXT.
               10  V-CHAR      PIC X OCCURS 0 TO 8 TIMES
                               DEPENDING ON V-LEN OF VSTRING.
      * The object in another record; elements that are groups.
       01  LINES-USED          PIC 9(2).
       01  ORDER-REC.
           05  O-MARK          PIC X(2).
           05  O-LINES.
               10  O-LINE      OCCURS 1 TO 4 TIMES
                               DEPENDING ON LINES-USED.
                   15  O-ITEM  PIC X(2).
                   15  O-QTY   PIC 9(2).
       01  WHOLE.
           05  FILLER          PIC S9(4) BINARY VALUE 3.
           05  FILLER          PIC X(8) VALUE "STUVWXYZ".
       01  SRC                 PIC X(10) VALUE "ABCDEFGHIJ".
       01  DST                 PIC X(12).
       01  L                   PIC S9(4) BINARY.
       01  L9                  PIC 9(3).
       01  I                   PIC 9(2).
       01  K                   PIC 9(2).
       01  TOTAL               PIC 9(4) VALUE 0.
      * Names for the values of a group, some in hexadecimal.
       01  FEEDBACK.
           05  TOKEN.
               88  TOKEN-NONE  VALUE X"0000000000000000".
               88  TOKEN-AB    VALUE "AB".
               88  TOKEN-LOW   VALUE "A" THRU "C".
               10  T-SEVERITY  PIC S9(4) BINARY.
               10  T-MESSAGE   PIC S9(4) BINARY.
               10  T-CASE      PIC X.
               10  T-FACILITY  PIC XXX.
           05  T-INFO          PIC S9(9) BINARY.
       PROCEDURE DIVISION.
       MAIN-PARA.
      * A group above the table, with the object outside it: as long
      * as the object says, to send and to receive.
           MOVE ALL "." TO VSTRING.
           MOVE 4 TO V-LEN.
           MOVE SRC TO V-TEXT.
           DISPLAY "A [" V-TEXT "]".
           MOVE ALL "-" TO DST.
           MOVE V-TEXT TO DST.
           DISPLAY "B [" DST "]".
           IF V-TEXT = "ABCD" DISPLAY "C IS ABCD" END-IF.
           IF V-TEXT = "ABCD    " DISPLAY "D AND WITH SPACES" END-IF.
           IF V-TEXT < "ABCE" DISPLAY "E BELOW ABCE" END-IF.
           MOVE 6 TO V-LEN.
           DISPLAY "F [" V-TEXT "]".
           MOVE "xyz" TO V-TEXT.
           DISPLAY "G [" V-TEXT "]".
      * No occurrence at all: nothing to send, nothing to receive.
           MOVE 0 TO V-LEN.
           DISPLAY "H [" V-TEXT "]".
           MOVE "QQQQ" TO V-TEXT.
           MOVE ALL "-" TO DST.
           MOVE V-TEXT TO DST.
           DISPLAY "I [" DST "]".
           MOVE 8 TO V-LEN.
           DISPLAY "J [" V-TEXT "]".
      * The record, with its object in it. Sent, it is as long as
      * the object says; received into, it is taken at its longest.
           MOVE 5 TO V-LEN.
           MOVE ALL "-" TO DST.
           MOVE VSTRING TO DST.
           DISPLAY "K [" DST(3:) "]".
           MOVE WHOLE TO VSTRING.
           DISPLAY "L " V-LEN " [" V-TEXT "]".
           MOVE 8 TO V-LEN.
           DISPLAY "M [" V-TEXT "]".
      * Every length there is.
           PERFORM VARYING K FROM 0 BY 1 UNTIL K > 8
               MOVE K TO V-LEN
               MOVE ALL "-" TO DST
               STRING "<" V-TEXT ">" DELIMITED BY SIZE INTO DST
               DISPLAY "N " K " [" V-TEXT "] " DST
           END-PERFORM.
      * Occurrences by their subscripts: storage, whatever the object.
           MOVE 3 TO V-LEN.
           MOVE 6 TO I.
           DISPLAY "O [" V-CHAR(I) "]".
           MOVE "Z" TO V-CHAR(I).
           MOVE 8 TO V-LEN.
           DISPLAY "P [" V-TEXT "]".
      * Elements that are groups, the object in another record.
           MOVE "<<" TO O-MARK.
           MOVE 2 TO LINES-USED.
           MOVE "aa11bb22cc33dd44" TO O-LINES.
           DISPLAY "Q [" ORDER-REC "]".
           MOVE 4 TO LINES-USED.
           MOVE "cc" TO O-ITEM(3).
           MOVE 33 TO O-QTY(3).
           MOVE "dd44" TO O-LINE(4).
           DISPLAY "R [" ORDER-REC "] [" O-LINES "]".
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > LINES-USED
               ADD O-QTY(I) TO TOTAL
           END-PERFORM.
           DISPLAY "S " TOTAL.
           MOVE 1 TO LINES-USED.
           IF O-LINES = "aa11" DISPLAY "T ONE LINE" END-IF.
           MOVE SPACES TO DST.
           STRING ORDER-REC "!" DELIMITED BY SIZE INTO DST.
           DISPLAY "U [" DST "]".
      * LENGTH OF: the bytes of an item, of a group, and of one
      * occurrence of a table.
           MOVE LENGTH OF SRC TO L.
           DISPLAY "V " L.
           MOVE LENGTH OF WHOLE TO L L9.
           DISPLAY "W " L " " L9.
           MOVE LENGTH OF V-CHAR TO L.
           DISPLAY "X " L.
           MOVE LENGTH OF O-LINE TO L.
           DISPLAY "Y " L.
           MOVE LENGTH OF T-INFO OF FEEDBACK TO L.
           DISPLAY "Z " L.
           MOVE LENGTH OF T-FACILITY TO V-LEN OF VSTRING.
           DISPLAY "LEN " V-LEN " [" V-TEXT "]".
      * Names for the values of a group.
           MOVE LOW-VALUES TO FEEDBACK.
           IF TOKEN-NONE DISPLAY "TOKEN-NONE" END-IF.
           SET TOKEN-AB TO TRUE.
           IF TOKEN-AB
               DISPLAY "TOKEN-AB [" T-CASE T-FACILITY "]"
           END-IF.
           IF TOKEN-LOW DISPLAY "TOKEN-LOW" END-IF.
           MOVE 1 TO T-SEVERITY.
           EVALUATE TRUE
               WHEN TOKEN-NONE DISPLAY "NONE"
               WHEN TOKEN-AB DISPLAY "AB"
               WHEN OTHER DISPLAY "ANOTHER TOKEN"
           END-EVALUATE.
           STOP RUN.
