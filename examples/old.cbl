      * SPDX-License-Identifier: AGPL-3.0-only
       IDENTIFICATION DIVISION.
       PROGRAM-ID. OLD.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  PRICE               PIC 9(5)V99 VALUE 12345.67.
       01  SHORT-PRICE         PIC 9(3).
       01  CODE-X              PIC X(3) VALUE "12A".
       01  SLOT-NO             PIC 9(2).
       01  SLOTS.
           05  SLOT            PIC 9 OCCURS 5 TIMES VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE PRICE TO SHORT-PRICE.
           MOVE CODE-X TO SLOT-NO.
           MOVE 1 TO SLOT (SLOT-NO).
           GO TO MAIN-PARA.
