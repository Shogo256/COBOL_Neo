      * SPDX-License-Identifier: AGPL-3.0-only
      * Signs at their edges: negative into unsigned, sign conditions,
      * comparisons across signs and usages, results that pass zero.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. SIGNS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  SZ                  PIC S9(3) VALUE -5.
       01  UZ                  PIC 9(3) VALUE 5.
       01  SP                  PIC S9(3) COMP-3 VALUE -5.
       01  UP-N                PIC 9(3) COMP-3 VALUE 5.
       01  SDEC                PIC S9V99 VALUE -0.40.
       01  R                   PIC S9(3).
       01  U                   PIC 9(3).
       01  RP                  PIC S9(3) COMP-3.
       01  UPK                 PIC 9(3) COMP-3.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE SZ TO U
           MOVE SP TO UPK
           DISPLAY "NEGATIVE TO UNSIGNED   " U " " UPK
           COMPUTE U = UZ - 8
           COMPUTE UPK = UP-N - 8
           DISPLAY "DIFFERENCE TO UNSIGNED " U " " UPK
           COMPUTE R = SDEC
           COMPUTE RP = SDEC
           IF R = 0 AND RP = 0
               DISPLAY "FRACTION CUT TO ZERO"
           END-IF
           COMPUTE R = SZ + UZ
           COMPUTE RP = SP + UP-N
           DISPLAY "SUM TO ZERO            " R " " RP
           COMPUTE R = SZ * SP
           COMPUTE RP = SZ * UZ
           DISPLAY "PRODUCTS               " R " " RP
           COMPUTE R = - SZ
           COMPUTE RP = - (SP - 1)
           DISPLAY "NEGATED                " R " " RP
           MOVE -999 TO R RP
           SUBTRACT 1 FROM R RP
           DISPLAY "PAST THE NEGATIVE END  " R " " RP
           MOVE 999 TO R RP
           ADD 1 TO R RP
           IF R = 0 AND RP = 0
               DISPLAY "PAST THE POSITIVE END"
           END-IF
           IF SZ < UZ DISPLAY "SZ < UZ" END-IF
           IF SZ = SP DISPLAY "SZ = SP" END-IF
           IF SP < UP-N DISPLAY "SP < UP-N" END-IF
           IF SZ NOT > SDEC DISPLAY "SZ NOT > SDEC" END-IF
           IF SDEC < 0 DISPLAY "SDEC < 0" END-IF
           IF SDEC > -0.41 DISPLAY "SDEC > -0.41" END-IF
           IF UZ = 5.00 DISPLAY "UZ = 5.00" END-IF
           IF SZ IS NEGATIVE DISPLAY "SZ NEGATIVE" END-IF
           IF UZ IS POSITIVE DISPLAY "UZ POSITIVE" END-IF
           IF SDEC IS NOT POSITIVE DISPLAY "SDEC NOT POSITIVE" END-IF
           COMPUTE R = SZ + 5
           IF R IS ZERO DISPLAY "R ZERO" END-IF
           IF R IS NOT NEGATIVE DISPLAY "R NOT NEGATIVE" END-IF
           IF SZ + UZ IS ZERO DISPLAY "SUM ZERO" END-IF
           IF SZ * SZ > 24 AND < 26 DISPLAY "SQUARE IS 25" END-IF
           STOP RUN.
