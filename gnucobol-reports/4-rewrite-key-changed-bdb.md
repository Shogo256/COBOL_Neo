<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Filed on 2026-12-06 (2026-12-05, 21:08 UTC) as https://sourceforge.net/p/gnucobol/bugs/1314/ (milestone: GC 3.2)

The text as filed.

## Title

BDB: REWRITE in sequential access with the prime key changed gives status 00 and moves the record

## Body

With an indexed file in ACCESS MODE SEQUENTIAL, a REWRITE after the program has changed the prime record key since the READ is carried out. The status is 00, NOT INVALID KEY is taken, and afterwards the file holds the record under the new key and none under the old one. The INVALID KEY condition should exist, with status 21, and the file should be left as it was.

This is the BDB handler. The branch of the same function for the ISAM handlers tests for it and returns 21.

### Version

    cobc (GnuCOBOL) 3.2.0, x86_64-pc-linux-gnu, GMP, indexed file handler BDB, -std=default

I have only built and run 3.2.0, with BDB. The code in question does the same in the 3.2 release, in branches/gnucobol-3.x and in trunk (read at r5794 on 2026-12-06).

### Program

           IDENTIFICATION DIVISION.
           PROGRAM-ID. REWKEY.
           ENVIRONMENT DIVISION.
           INPUT-OUTPUT SECTION.
           FILE-CONTROL.
               SELECT F ASSIGN TO "rewkey.dat"
                   ORGANIZATION IS INDEXED
                   ACCESS MODE IS SEQUENTIAL
                   RECORD KEY IS F-KEY
                   FILE STATUS IS ST.
           DATA DIVISION.
           FILE SECTION.
           FD  F.
           01  F-REC.
               05  F-KEY PIC 99.
               05  F-VAL PIC X(3).
           WORKING-STORAGE SECTION.
           01  ST PIC XX.
           PROCEDURE DIVISION.
               OPEN OUTPUT F.
               MOVE 10 TO F-KEY. MOVE "TEN" TO F-VAL. WRITE F-REC.
               MOVE 30 TO F-KEY. MOVE "THR" TO F-VAL. WRITE F-REC.
               CLOSE F.
               OPEN I-O F.
               READ F.
               DISPLAY "1: READ     " ST " " F-REC.
               MOVE 20 TO F-KEY.
               REWRITE F-REC
                   INVALID KEY
                       DISPLAY "2: REWRITE  " ST " INVALID KEY"
                   NOT INVALID KEY
                       DISPLAY "2: REWRITE  " ST " NOT INVALID KEY"
               END-REWRITE.
               CLOSE F.
               OPEN INPUT F.
               PERFORM UNTIL ST NOT = "00"
                   READ F
                       AT END CONTINUE
                       NOT AT END DISPLAY "3: IN FILE  " F-REC
                   END-READ
               END-PERFORM.
               CLOSE F.
               STOP RUN.

### Result with `cobc -x rewrite-key.cob`

    1: READ     00 10TEN
    2: REWRITE  00 NOT INVALID KEY
    3: IN FILE  20TEN
    3: IN FILE  30THR

### Expected

    1: READ     00 10TEN
    2: REWRITE  21 INVALID KEY
    3: IN FILE  10TEN
    3: IN FILE  30THR

In sequential access a REWRITE replaces the record that the READ before it retrieved, and the prime record key must still hold the value that record has. Where it does not, the INVALID KEY condition exists and nothing is rewritten. (So IBM's Enterprise COBOL Language Reference has it too, under "REWRITE statement", "INVALID KEY phrases".) Here the record with key 10 is gone and a record with key 20 is there, which no statement of the program wrote.

### Where

`indexed_rewrite` in libcob/fileio.c (line 5714 in the 3.2 release, 5910 in branches/gnucobol-3.x). Its branch for the ISAM handlers begins with the test (lines 5734 to 5737 in 3.2, 5931 to 5934 in 3.x):

    if (f->access_mode == COB_ACCESS_SEQUENTIAL
    &&  indexed_cmpkey(fh, f->record->data, 0, 0) != 0) {
        return COB_STATUS_21_KEY_INVALID;
    }

The branch for BDB (from line 5833 in 3.2, 6027 in 3.x) has no such test. It deletes the current record and then writes the record area:

    /* Delete the current record */
    ret = indexed_delete_internal (f, 1);
    ...
    /* Write data */
    bdb_setkey(f, 0);
    ret = indexed_write_internal (f, 1, opt);

In sequential access `indexed_delete_internal` does not take the key from the record area (line 3974 in 3.2, 4101 in 3.x):

    /* Find the primary key */
    if (f->access_mode != COB_ACCESS_SEQUENTIAL) {
        bdb_setkey(f, 0);
    }

so what it deletes is the record last read. `bdb_setkey(f, 0)` in `indexed_rewrite` then takes the changed key from the record area, and the record is written under it.

In trunk the function is `ix_bdb_rewrite` in libcob/fbdb.c (line 2067), with the same two steps and no test, and `ix_bdb_delete_internal` (line 1103) has the same condition.

A test at the head of the BDB branch like the one of the ISAM branch, of the prime key in the record area against the key of the record last read, looks like the fix; I have not built it.
