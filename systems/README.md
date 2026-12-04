<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Three systems in COBOL Neo

Whole programs, each with the data it reads and the output it must write.
`tests/systems.rs` translates each at `strict`, runs it in the reference
interpreter and under GnuCOBOL, and holds both against `expected/`.

| Directory | Program | Size |
|---|---|---|
| `interest/` | interest, tax and net pay for each account | small |
| `ledger/` | the day's deposits, withdrawals and transfers against an account master | middle |
| `clearing/` | between the banks' systems and settlement: fees, caps, holds, returns, netting | the middle of a larger system |

The files under `data/` and `expected/` are written by
`tools/model.py`, which states each system's rules a second time in
Python: `python3 systems/tools/model.py` from the repository root writes
them again, the same. They are data, with no place for a licence line of
their own; they are part of COBOL Neo and under its licence (see
[../NOTICE](../NOTICE)).
