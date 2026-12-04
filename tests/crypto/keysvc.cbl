      * SPDX-License-Identifier: AGPL-3.0-only
      * A program that calls ICSF, for the cryptography inventory. It is
      * outside what COBOL Neo 0.1 translates (CALL), and is only read.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. KEYSVC.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-RETURN-CODE          PIC S9(9) COMP.
       01  WS-REASON-CODE          PIC S9(9) COMP.
       01  WS-EXIT-LEN             PIC S9(9) COMP VALUE 0.
       01  WS-EXIT-DATA            PIC X(4).
       01  WS-RULE-COUNT           PIC S9(9) COMP VALUE 2.
       01  WS-RULES                PIC X(16) VALUE "AES     PKCS-PAD".
       01  WS-SERVICE              PIC X(8).
       01  WS-TEXT                 PIC X(64).
       PROCEDURE DIVISION.
       MAIN-PARA.
           CALL 'CSNBSAE' USING WS-RETURN-CODE WS-REASON-CODE
               WS-EXIT-LEN WS-EXIT-DATA WS-RULE-COUNT WS-RULES
           CALL "CSNBOWH" USING WS-RETURN-CODE WS-REASON-CODE
               WS-EXIT-LEN WS-EXIT-DATA WS-RULE-COUNT WS-RULES
           MOVE 'CSNDDSG' TO WS-SERVICE
           CALL WS-SERVICE USING WS-RETURN-CODE WS-REASON-CODE
           CALL 'CSFPGSK' USING WS-RETURN-CODE WS-REASON-CODE
           CALL 'CSNBENC' USING WS-RETURN-CODE WS-REASON-CODE
           CALL 'csnbenc' USING WS-RETURN-CODE WS-REASON-CODE
           CALL 'CSNBZZZ' USING WS-RETURN-CODE WS-REASON-CODE
           CALL 'PRINTSUB' USING WS-TEXT
           MOVE "CSNBENC IS THE ENCIPHER SERVICE" TO WS-TEXT
           GOBACK.
