      * SPDX-License-Identifier: AGPL-3.0-only
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CMPNEG.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  U PIC 9(2) VALUE 6.
       01  S PIC S9(2) VALUE -6.
           88  S-LOW VALUE -250 THRU -1.
       01  P PIC S9(2) COMP-3 VALUE -6.
       PROCEDURE DIVISION.
           IF U > -250 DISPLAY "1: U > -250 TRUE"
           ELSE DISPLAY "1: U > -250 FALSE" END-IF.
           IF U < -250 DISPLAY "2: U < -250 TRUE"
           ELSE DISPLAY "2: U < -250 FALSE" END-IF.
           IF S >= -100 DISPLAY "3: S >= -100 TRUE"
           ELSE DISPLAY "3: S >= -100 FALSE" END-IF.
           IF S > -99 DISPLAY "4: S > -99 TRUE"
           ELSE DISPLAY "4: S > -99 FALSE" END-IF.
           IF P > -250 DISPLAY "5: P > -250 TRUE"
           ELSE DISPLAY "5: P > -250 FALSE" END-IF.
           IF S + 0 > -250 DISPLAY "6: S + 0 > -250 TRUE"
           ELSE DISPLAY "6: S + 0 > -250 FALSE" END-IF.
           IF S-LOW DISPLAY "7: S-LOW TRUE"
           ELSE DISPLAY "7: S-LOW FALSE" END-IF.
           EVALUATE S
               WHEN -250 THRU -1 DISPLAY "8: WHEN -250 THRU -1"
               WHEN OTHER DISPLAY "8: WHEN OTHER"
           END-EVALUATE.
           STOP RUN.
