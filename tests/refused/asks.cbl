      * SPDX-License-Identifier: AGPL-3.0-only
      * A program outside what COBOL Neo reads (ACCEPT, INSPECT): for
      * the tests that need a source that is refused.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ASKS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-NAME             PIC X(20).
       01  WS-COUNT            PIC 9(3) VALUE 0.
       01  WS-TIMES            PIC 9(2) VALUE 3.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM ASK-ONCE WS-TIMES TIMES.
           DISPLAY "SPACES SEEN: " WS-COUNT.
           STOP RUN.
       ASK-ONCE.
           DISPLAY "NAME?".
           ACCEPT WS-NAME.
           INSPECT WS-NAME TALLYING WS-COUNT FOR ALL SPACES.
