      * SPDX-License-Identifier: AGPL-3.0-only
      * COBOL written before COBOL Neo may use Neo's words as names.
      * They are read by their place, so this is still COBOL Neo. Also
      * here: names used twice and told apart by OF and IN.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. NAMES.
       AUTHOR. SOMEONE, LONG AGO.
       DATE-WRITTEN. 1987-06-05.
       ENVIRONMENT DIVISION.
       CONFIGURATION SECTION.
       SOURCE-COMPUTER. IBM-370.
       OBJECT-COMPUTER. IBM-370.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  NEO                 PIC 9(2) VALUE 1.
       01  UNTRUSTED.
           05  RANGE           PIC 9(3) VALUE 10.
           05  DISCRIMINATED   PIC X(3) VALUE "ABC".
       01  TRUNCATED           PIC 9(3) VALUE 0.
       01  VALIDATE-COUNT      PIC 9(2) VALUE 0.
       01  OLD-REC.
           05  AMOUNT          PIC 9(4) VALUE 1200.
           05  DETAILS.
               10  CODE-N      PIC 9(2) VALUE 7.
       01  NEW-REC.
           05  AMOUNT          PIC 9(4) VALUE 3400.
           05  DETAILS.
               10  CODE-N      PIC 9(2) VALUE 9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM CHECK-IT
           PERFORM CHECK-IT 2 TIMES
           MOVE RANGE TO TRUNCATED
           ADD NEO TO TRUNCATED RANGE
           DISPLAY NEO " " RANGE " " DISCRIMINATED " " TRUNCATED
           DISPLAY UNTRUSTED
           ADD AMOUNT OF OLD-REC TO AMOUNT OF NEW-REC
           MOVE CODE-N OF DETAILS OF OLD-REC TO CODE-N IN NEW-REC
           DISPLAY AMOUNT IN NEW-REC " " CODE-N OF NEW-REC " "
               VALIDATE-COUNT
           STOP RUN.
       CHECK-IT.
           ADD 1 TO VALIDATE-COUNT.
