000050* SPDX-License-Identifier: AGPL-3.0-only                          CUSTRPT1
000100 IDENTIFICATION DIVISION.                                         CUSTRPT1
000200 PROGRAM-ID. CUSTRPT.                                             CUSTRPT1
000300 AUTHOR. J SMITH.                                                 CUSTRPT1
000400 INSTALLATION. HEAD OFFICE.                                       CUSTRPT1
000500 DATE-WRITTEN. 03/14/89.                                          CUSTRPT1
000600 DATE-COMPILED.                                                   CUSTRPT1
000700 SECURITY. NONE.                                                  CUSTRPT1
000800*REMARKS. CUSTOMER BALANCE REPORT. READS THE CUSTOMER FILE AND    CUSTRPT1
000900*         LISTS EACH BALANCE, WITH A COUNT AND AN AVERAGE.        CUSTRPT1
001000 ENVIRONMENT DIVISION.                                            CUSTRPT1
001100 CONFIGURATION SECTION.                                           CUSTRPT1
001200 SOURCE-COMPUTER. IBM-3090.                                       CUSTRPT1
001300 OBJECT-COMPUTER. IBM-3090.                                       CUSTRPT1
001400 INPUT-OUTPUT SECTION.                                            CUSTRPT1
001500 FILE-CONTROL.                                                    CUSTRPT1
001600     SELECT CUST-FILE ASSIGN TO CUSTIN                            CUSTRPT1
001700         ORGANIZATION IS LINE SEQUENTIAL.                         CUSTRPT1
001800     SELECT RPT-FILE ASSIGN TO CUSTOUT                            CUSTRPT1
001900         ORGANIZATION IS LINE SEQUENTIAL.                         CUSTRPT1
002000 DATA DIVISION.                                                   CUSTRPT1
002100 FILE SECTION.                                                    CUSTRPT1
002200 FD  CUST-FILE                                                    CUSTRPT1
002300     LABEL RECORDS ARE STANDARD.                                  CUSTRPT1
002400 01  CUST-REC.                                                    CUSTRPT1
002500     05  CUST-NO             PIC 9(5).                            CUSTRPT1
002600     05  CUST-NAME           PIC X(15).                           CUSTRPT1
002700     05  CUST-BAL            PIC S9(5)V99.                        CUSTRPT1
002800     05  CUST-TYPE           PIC X.                               CUSTRPT1
002900 FD  RPT-FILE                                                     CUSTRPT1
003000     LABEL RECORDS ARE OMITTED.                                   CUSTRPT1
003100 01  RPT-REC                 PIC X(40).                           CUSTRPT1
003200 WORKING-STORAGE SECTION.                                         CUSTRPT1
003300 77  WS-COUNT                PIC 9(3) VALUE ZERO.                 CUSTRPT1
003400 77  WS-TOTAL                PIC S9(7)V99 VALUE ZERO.             CUSTRPT1
003500 77  WS-SHORT                PIC 9(3).                            CUSTRPT1
003600 77  WS-AVG                  PIC S9(5)V99.                        CUSTRPT1
003700 01  WS-LINE.                                                     CUSTRPT1
003800     05  WL-NO               PIC 9(5).                            CUSTRPT1
003900     05  FILLER              PIC X VALUE SPACE.                   CUSTRPT1
004000     05  WL-NAME             PIC X(15).                           CUSTRPT1
004100     05  FILLER              PIC X VALUE SPACE.                   CUSTRPT1
004200     05  WL-BAL              PIC S9(5)V99.                        CUSTRPT1
004300     05  FILLER              PIC X(3).                            CUSTRPT1
004400     05  WL-FLAG             PIC X(8).                            CUSTRPT1
004500 PROCEDURE DIVISION.                                              CUSTRPT1
004600 0000-MAIN.                                                       CUSTRPT1
004700     OPEN INPUT CUST-FILE OUTPUT RPT-FILE.                        CUSTRPT1
004800 0100-READ.                                                       CUSTRPT1
004900     READ CUST-FILE AT END GO TO 0900-FINISH.                     CUSTRPT1
005000     ADD 1 TO WS-COUNT.                                           CUSTRPT1
005100     PERFORM 0200-PROCESS THRU 0200-EXIT.                         CUSTRPT1
005200     GO TO 0100-READ.                                             CUSTRPT1
005300 0200-PROCESS.                                                    CUSTRPT1
005400     MOVE CUST-NO TO WL-NO.                                       CUSTRPT1
005500     MOVE CUST-NAME TO WL-NAME.                                   CUSTRPT1
005600     MOVE CUST-BAL TO WL-BAL.                                     CUSTRPT1
005700     ADD CUST-BAL TO WS-TOTAL.                                    CUSTRPT1
005800*    CLOSED ACCOUNTS ARE COUNTED BUT NOT LISTED.                  CUSTRPT1
005900     IF CUST-TYPE = "X" GO TO 0200-EXIT.                          CUSTRPT1
006000     IF CUST-BAL IS NEGATIVE                                      CUSTRPT1
006100         MOVE "OVERDRAWN" TO WL-FLAG                              CUSTRPT1
006200     ELSE                                                         CUSTRPT1
006300         MOVE "OK" TO WL-FLAG.                                    CUSTRPT1
006400     MOVE CUST-BAL TO WS-SHORT.                                   CUSTRPT1
006500     WRITE RPT-REC FROM WS-LINE.                                  CUSTRPT1
006600     DISPLAY WL-NO " " WS-SHORT.                                  CUSTRPT1
006700 0200-EXIT.                                                       CUSTRPT1
006800     EXIT.                                                        CUSTRPT1
006900 0900-FINISH.                                                     CUSTRPT1
007000     DIVIDE WS-TOTAL BY WS-COUNT GIVING WS-AVG ROUNDED.           CUSTRPT1
007100     DISPLAY "CUSTOMERS " WS-COUNT " TOTAL " WS-TOTAL             CUSTRPT1
007200         " AVERAGE " WS-AVG.                                      CUSTRPT1
007300     CLOSE CUST-FILE RPT-FILE.                                    CUSTRPT1
007400     STOP RUN.                                                    CUSTRPT1
