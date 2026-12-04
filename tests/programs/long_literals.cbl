      * SPDX-License-Identifier: AGPL-3.0-only
      * Literals longer than a line, continued in the source with a
      * hyphen in column 7 and continued again in the generated COBOL;
      * quotation marks inside literals, and both kinds of delimiter.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. LONG-LITERALS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  BANNER              PIC X(90) VALUE "0123456789ABCDEFGHIJKLMN
      -    "OPQRSTUVWXYZ0123456789abcdefghijklmnopqrstuvwxyz!#$%&()*+,-.
      -    "/:".
       01  QUOTED              PIC X(30) VALUE "SAY ""HI"" TO 'THEM'".
       01  SINGLE              PIC X(30) VALUE 'IT''S "QUOTED" HERE'.
       01  WIDE                PIC X(120).
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY BANNER
           DISPLAY QUOTED
           DISPLAY SINGLE
           MOVE "THIS LITERAL IS LONG ENOUGH THAT IT CANNOT STAY ON ONE
      -    "LINE OF THE SOURCE, NOR ON ONE LINE OF THE GENERATED COBOL,
      -    " SO IT IS CONTINUED TWICE." TO WIDE
           DISPLAY WIDE
           MOVE "A QUOTATION MARK NEAR THE BREAK: 01234567890123456789""
      -    """ AND THEN MORE TEXT AFTER IT, AND ""MORE"", AND MORE"
               TO WIDE
           DISPLAY WIDE
           DISPLAY "SHORT " "PIECES " 'IN ' "ONE " 'DISPLAY'
           DISPLAY "A LONG LITERAL IN A DISPLAY STATEMENT, WHICH ALSO HA
      -    "S TO BE BROKEN WHEN THE COBOL IS WRITTEN OUT AGAIN."
           STOP RUN.
