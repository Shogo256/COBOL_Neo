      * SPDX-License-Identifier: AGPL-3.0-only
      * ROUNDED and each rounding mode, at and around the half, both
      * signs, zoned and packed receivers.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ROUNDING.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  VALS.
           05  FILLER          PIC S9(2)V9(3) VALUE 2.500.
           05  FILLER          PIC S9(2)V9(3) VALUE -2.500.
           05  FILLER          PIC S9(2)V9(3) VALUE 3.500.
           05  FILLER          PIC S9(2)V9(3) VALUE -3.500.
           05  FILLER          PIC S9(2)V9(3) VALUE 2.499.
           05  FILLER          PIC S9(2)V9(3) VALUE -2.499.
           05  FILLER          PIC S9(2)V9(3) VALUE 2.501.
           05  FILLER          PIC S9(2)V9(3) VALUE -2.501.
           05  FILLER          PIC S9(2)V9(3) VALUE 0.500.
           05  FILLER          PIC S9(2)V9(3) VALUE -0.500.
           05  FILLER          PIC S9(2)V9(3) VALUE 0.001.
           05  FILLER          PIC S9(2)V9(3) VALUE -0.001.
           05  FILLER          PIC S9(2)V9(3) VALUE 9.999.
           05  FILLER          PIC S9(2)V9(3) VALUE -9.999.
           05  FILLER          PIC S9(2)V9(3) VALUE 7.000.
           05  FILLER          PIC S9(2)V9(3) VALUE 0.
       01  VAL-TABLE REDEFINES VALS.
           05  V               PIC S9(2)V9(3) OCCURS 16 TIMES.
       01  I                   PIC 9(2).
       01  RZ                  PIC S9(3).
       01  RP                  PIC S9(3) COMP-3.
       01  RDEC                  PIC S9(2)V9.
       01  RU                  PIC 9(3).
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 16
               DISPLAY "VALUE " V(I)
               COMPUTE RZ = V(I)
               COMPUTE RP = V(I)
               DISPLAY "  NONE                   " RZ " " RP
               COMPUTE RZ ROUNDED = V(I)
               COMPUTE RP ROUNDED = V(I)
               COMPUTE RDEC ROUNDED = V(I) / 2
               COMPUTE RU ROUNDED = V(I)
               DISPLAY "  ROUNDED                " RZ " " RP " " RDEC
                   " " RU
               COMPUTE RZ ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO = V(I)
               COMPUTE RP ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO = V(I)
               DISPLAY "  NEAREST-AWAY-FROM-ZERO " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS NEAREST-EVEN = V(I)
               COMPUTE RP ROUNDED MODE IS NEAREST-EVEN = V(I)
               DISPLAY "  NEAREST-EVEN           " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS NEAREST-TOWARD-ZERO = V(I)
               COMPUTE RP ROUNDED MODE IS NEAREST-TOWARD-ZERO = V(I)
               DISPLAY "  NEAREST-TOWARD-ZERO    " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS AWAY-FROM-ZERO = V(I)
               COMPUTE RP ROUNDED MODE IS AWAY-FROM-ZERO = V(I)
               DISPLAY "  AWAY-FROM-ZERO         " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS TOWARD-GREATER = V(I)
               COMPUTE RP ROUNDED MODE IS TOWARD-GREATER = V(I)
               DISPLAY "  TOWARD-GREATER         " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS TOWARD-LESSER = V(I)
               COMPUTE RP ROUNDED MODE IS TOWARD-LESSER = V(I)
               DISPLAY "  TOWARD-LESSER          " RZ " " RP
               COMPUTE RZ ROUNDED MODE IS TRUNCATION = V(I)
               COMPUTE RP ROUNDED MODE IS TRUNCATION = V(I)
               DISPLAY "  TRUNCATION             " RZ " " RP
               ADD V(I) 0.25 GIVING RDEC ROUNDED
               MULTIPLY V(I) BY 1.5 GIVING RZ ROUNDED
               DIVIDE V(I) BY 4 GIVING RP ROUNDED
               SUBTRACT V(I) FROM 0.05 GIVING RU ROUNDED
               DISPLAY "  STATEMENTS             " RDEC " " RZ " " RP
                   " " RU
           END-PERFORM
           STOP RUN.
