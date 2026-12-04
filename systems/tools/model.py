# SPDX-License-Identifier: AGPL-3.0-only
"""The rules of the three systems, written a second time, in Python.

Each system under systems/ is a COBOL Neo program. This file states the
same rules with Python's decimal arithmetic and writes the input data and
the output each program must produce (its files, what it displays, its
exit status) into the system's data/ and expected/ directories. The tests
run the COBOL, in the reference interpreter and under GnuCOBOL, and
compare. Nothing here is generated from the COBOL, or the other way round:
a mistake has to be made twice, the same way, to go unnoticed.

Run from the repository root:  python3 systems/tools/model.py
"""
import os
import random
from decimal import Decimal as D, ROUND_HALF_EVEN, ROUND_HALF_UP, ROUND_DOWN

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")


def put(system, kind, name, data):
    d = os.path.join(ROOT, system, kind)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, name), "wb") as f:
        f.write(data if isinstance(data, bytes) else data.encode("ascii"))


def zoned(value, digits, scale=0, signed=False):
    """A zoned decimal as GnuCOBOL holds it: digits, the sign in the zone
    of the last one."""
    n = int((abs(D(value)) * (10 ** scale)).to_integral_value(ROUND_DOWN))
    s = str(n).rjust(digits, "0")
    assert len(s) == digits, (value, digits)
    if signed and D(value) < 0 and n != 0:
        s = s[:-1] + chr(ord(s[-1]) + 0x40)
    return s


def packed(value, digits, scale=0, signed=True):
    n = int((abs(D(value)) * (10 ** scale)).to_integral_value(ROUND_DOWN))
    s = str(n).rjust(digits, "0")
    assert len(s) == digits
    size = digits // 2 + 1
    nibbles = [0] * (size * 2 - 1 - digits) + [int(c) for c in s]
    nibbles.append(0xF if not signed else (0xD if D(value) < 0 and n != 0 else 0xC))
    return bytes((nibbles[i] << 4) | nibbles[i + 1] for i in range(0, len(nibbles), 2))


def shown(value, digits, scale=0, signed=False):
    """A numeric item as DISPLAY shows it."""
    v = D(value)
    n = int((abs(v) * (10 ** scale)).to_integral_value(ROUND_DOWN))
    s = str(n).rjust(digits, "0")
    out = ("-" if v < 0 and n != 0 else "+") if signed else ""
    out += s[: digits - scale]
    if scale:
        out += "." + s[digits - scale:]
    return out


# ---------------------------------------------------------------- interest

def interest():
    rng = random.Random(1)
    lines = []
    kinds = "SCT"
    for k in range(40):
        acct = 100000 + rng.randrange(900000)
        kind = rng.choice(kinds)
        amount = D(rng.randrange(0, 10 ** 11)) / 100
        if k % 7 == 0:
            amount = D("999999999.99")
        rate = D(rng.randrange(0, 2001)) / 10000
        days = rng.randrange(1, 367)
        lines.append(zoned(acct, 6) + kind + zoned(amount, 11, 2) + zoned(rate, 5, 4) + zoned(days, 3))
    # What should not get through.
    lines[3] = "12345XS0000100000000250365"           # not a number
    lines[9] = "099999S00001000000002500365"[:26]     # account below 100000
    lines[14] = lines[14][:18] + "25000" + lines[14][23:]   # rate 2.5, above 0.2
    lines[19] = lines[19][:23] + "000"                # no days
    lines[24] = lines[24][:23] + "367"                # too many days
    lines[29] = lines[29][:6] + "X" + lines[29][7:]   # no such kind
    lines[33] = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    put("interest", "data", "balances.txt", "".join(l + "\n" for l in lines))

    names = {"S": "SAVINGS ", "C": "CURRENT ", "T": "TERM    "}
    totals = {k: [0, D(0), D(0)] for k in kinds}
    pay, rej, out = [], [], []
    read = paid = rejected = 0
    for l in lines:
        read += 1
        acct, kind, amount, rate, days = l[:6], l[6], l[7:18], l[18:23], l[23:26]
        numeric = all(x.isdigit() for x in (acct, amount, rate, days))
        ok = numeric and 100000 <= int(acct) <= 999999 and D(rate) / 10000 <= D("0.2") and 1 <= int(days) <= 366
        reason = None
        if not ok:
            reason = "NOT VALID "
        elif kind not in kinds:
            reason = "BAD KIND  "
        if reason:
            out.append("REJECTED RECORD %s: %s" % (shown(read, 7), reason))
            rej.append(l.rstrip(" ") + "\n")
            rejected += 1
            continue
        a, r = D(amount) / 100, D(rate) / 10000
        gross = (a * r * int(days) / 365).quantize(D("0.01"), ROUND_HALF_EVEN)
        tax = (gross * D("0.20315")).quantize(D("0.01"), ROUND_DOWN)
        net = gross - tax
        pay.append("%s %s %s %s %s\n" % (acct, kind, zoned(gross, 11, 2), zoned(tax, 11, 2), zoned(net, 11, 2)))
        paid += 1
        t = totals[kind]
        t[0] += 1
        t[1] += gross
        t[2] += tax
    for k in kinds:
        t = totals[k]
        out.append("%s %s %s %s" % (names[k], shown(t[0], 7), shown(t[1], 13, 2), shown(t[2], 13, 2)))
    out.append("READ %s PAID %s REJECTED %s" % (shown(read, 7), shown(paid, 7), shown(rejected, 7)))
    put("interest", "expected", "payments.txt", "".join(pay))
    put("interest", "expected", "rejects.txt", "".join(rej))
    put("interest", "expected", "stdout.txt", "".join(o + "\n" for o in out))
    put("interest", "expected", "exit.txt", "0\n")


# ------------------------------------------------------------------ ledger

def ledger():
    rng = random.Random(2)
    accounts = []
    no = 100000
    for k in range(60):
        no += rng.randrange(1, 9000)
        status = "A"
        if k % 11 == 5:
            status = "F"
        if k % 13 == 7:
            status = "C"
        balance = D(rng.randrange(-5000000, 90000000)) / 100
        limit = rng.choice([0, 0, 100000, 500000])
        if balance < -limit:
            balance = D(-limit)
        accounts.append({"no": no, "name": ("ACCT%03d" % k).ljust(12), "balance": balance, "limit": limit, "status": status})
    master = b"".join(
        zoned(a["no"], 6).encode() + a["name"].encode() + packed(a["balance"], 13, 2) + packed(a["limit"], 9, 0, signed=False) + a["status"].encode()
        for a in accounts
    )
    assert len(master) == 31 * len(accounts)
    put("ledger", "data", "master.dat", master)

    nos = [a["no"] for a in accounts]
    tx = []
    for k in range(400):
        seq = k + 1
        kind = rng.choice("DDWWWT")
        amount = D(rng.randrange(1, 20000000)) / 100
        if k % 17 == 0:
            amount = D(rng.randrange(1, 9000000000)) / 100      # sometimes more than is there
        if kind == "T":
            a, b = rng.choice(nos), rng.choice(nos)
            if k % 29 == 0:
                b = a
            if k % 31 == 0:
                b = 999999
            body = zoned(a, 6) + zoned(b, 6) + zoned(amount, 11, 2)
        else:
            a = rng.choice(nos)
            if k % 37 == 0:
                a = 100001                                       # no such account
            body = zoned(a, 6) + zoned(amount, 11, 2) + "      "
        tx.append(kind + zoned(seq, 6) + body)
    # What should not get through VALIDATE.
    tx[10] = "W" + "00001A" + tx[10][7:]
    tx[20] = "X" + tx[20][1:]
    tx[30] = tx[30][:7] + "09999900000001000      "            # account below 100000
    tx[40] = "D" + zoned(41, 6) + zoned(nos[3], 6) + "00000000000" + "      "   # nothing to deposit
    tx[50] = "T" + zoned(51, 6) + zoned(nos[4], 6) + "12AB56" + zoned(D("10"), 11, 2)
    tx[60] = "garbage"
    tx[70] = "D" + "000000" + tx[70][7:]                        # sequence 0
    put("ledger", "data", "transactions.txt", "".join(t.rstrip(" ") + "\n" for t in tx))

    table = {a["no"]: dict(a) for a in accounts}
    before = sum(a["balance"] for a in accounts)
    deposits = withdrawn = D(0)
    fees = 0
    journal, rejects = [], []
    n_tx = applied = refused = invalid = 0

    def line(seq, kind, result, account, amount, fee, balance):
        return "%s %s %s %s %s %s %s\n" % (zoned(seq, 6), kind, result.ljust(8), zoned(account, 6), zoned(amount, 11, 2), zoned(fee, 3), zoned(balance, 13, 2, signed=True))

    def take(acc, amount, fee):
        """The account pays amount and fee, or a reason why not."""
        if acc["status"] == "F":
            return "FROZEN"
        if acc["status"] != "A":
            return "CLOSED"
        if acc["balance"] - (amount + fee) < -acc["limit"]:
            return "NO FUNDS"
        acc["balance"] -= amount + fee
        return None

    for raw in tx:
        n_tx += 1
        t = raw.ljust(30)[:30]
        kind, seq, body = t[0], t[1:7], t[7:30]
        head_ok = seq.isdigit() and 1 <= int(seq) <= 999999

        def bad():
            nonlocal invalid
            rejects.append(raw.rstrip(" ") + "\n")
            invalid += 1
            journal.append(line(n_tx % 1000000, "?", "INVALID", 0, 0, 0, 0))

        if not head_ok or kind not in "DWT":
            bad()
            continue
        if kind in "DW":
            acct, amount = body[:6], body[6:17]
            if not (acct.isdigit() and amount.isdigit() and 100000 <= int(acct) and 1 <= int(amount)):
                bad()
                continue
            amount = D(amount) / 100
            acc = table.get(int(acct))
            if acc is None:
                refused += 1
                journal.append(line(seq, kind, "NO ACCT", acct, amount, 0, 0))
                continue
            if kind == "D":
                if acc["status"] == "C":
                    refused += 1
                    journal.append(line(seq, kind, "CLOSED", acct, amount, 0, 0))
                    continue
                acc["balance"] += amount
                deposits += amount
                applied += 1
                journal.append(line(seq, kind, "APPLIED", acct, amount, 0, acc["balance"]))
            else:
                fee = 110 if amount < 30000 else 220
                why = take(acc, amount, fee)
                if why:
                    refused += 1
                    journal.append(line(seq, kind, why, acct, amount, 0, 0))
                    continue
                withdrawn += amount
                fees += fee
                applied += 1
                journal.append(line(seq, kind, "APPLIED", acct, amount, fee, acc["balance"]))
        else:
            a, b, amount = body[:6], body[6:12], body[12:23]
            if not (a.isdigit() and b.isdigit() and amount.isdigit() and 100000 <= int(a) and 100000 <= int(b) and 1 <= int(amount)):
                bad()
                continue
            amount = D(amount) / 100
            src, dst = table.get(int(a)), table.get(int(b))
            if src is None or dst is None:
                refused += 1
                journal.append(line(seq, kind, "NO ACCT", a, amount, 0, 0))
                continue
            if src is dst:
                refused += 1
                journal.append(line(seq, kind, "SAME", a, amount, 0, 0))
                continue
            if dst["status"] == "C":
                refused += 1
                journal.append(line(seq, kind, "CLOSED", a, amount, 0, 0))
                continue
            why = take(src, amount, 330)
            if why:
                refused += 1
                journal.append(line(seq, kind, why, a, amount, 0, 0))
                continue
            dst["balance"] += amount
            withdrawn += amount
            deposits += amount
            fees += 330
            applied += 1
            journal.append(line(seq, kind, "APPLIED", a, amount, 330, src["balance"]))

    after = sum(table[n]["balance"] for n in nos)
    new_master = b"".join(
        zoned(n, 6).encode() + table[n]["name"].encode() + packed(table[n]["balance"], 13, 2) + packed(table[n]["limit"], 9, 0, signed=False) + table[n]["status"].encode()
        for n in nos
    )
    out = [
        "ACCOUNTS LOADED %s" % shown(len(accounts), 3),
        "TRANSACTIONS %s APPLIED %s REFUSED %s INVALID %s" % (shown(n_tx, 7), shown(applied, 7), shown(refused, 7), shown(invalid, 7)),
        "BEFORE    %s" % shown(before, 15, 2, True),
        "DEPOSITS  %s" % shown(deposits, 15, 2, True),
        "WITHDRAWN %s" % shown(withdrawn, 15, 2, True),
        "FEES      %s" % shown(fees, 9, 0, True),
        "AFTER     %s" % shown(after, 15, 2, True),
        "THE BOOKS BALANCE",
    ]
    assert after == before + deposits - withdrawn - fees
    put("ledger", "expected", "master.new", new_master)
    put("ledger", "expected", "journal.txt", "".join(journal))
    put("ledger", "expected", "rejects.txt", "".join(rejects))
    put("ledger", "expected", "stdout.txt", "".join(o + "\n" for o in out))
    put("ledger", "expected", "exit.txt", "0\n")


# ---------------------------------------------------------------- clearing

def clearing():
    rng = random.Random(3)
    banks = []
    code = 0
    for k in range(14):
        code += rng.randrange(1, 700)
        status = "S" if k in (5, 11) else "A"
        cap = rng.choice([3000000, 20000000, 80000000, 400000000, 99999999999])
        banks.append({"code": code, "name": ("BANK-%02d" % k).ljust(10), "status": status, "cap": cap,
                      "out": 0, "in": 0, "fees": 0, "sent": 0})
    put("clearing", "data", "banks.txt",
        "".join("%04d%s%s%011d\n" % (b["code"], b["name"], b["status"], b["cap"]) for b in banks))
    tiers = [(100000, D("0.00100"), 50, 200), (10000000, D("0.00050"), 100, 3000), (99999999999, D("0.00010"), 1000, 50000)]
    put("clearing", "data", "tiers.txt",
        "".join("%011d%s%05d%07d\n" % (u, zoned(r, 6, 5), lo, hi) for (u, r, lo, hi) in tiers))

    codes = [b["code"] for b in banks]
    lines = []
    seq = 0
    sent_seqs = []
    for k in range(430):
        seq += rng.randrange(1, 4)
        if k % 9 == 8 and sent_seqs:
            orig = rng.choice(sent_seqs)
            if k % 45 == 44:
                orig = 9999998                     # never sent
            lines.append("R%07d%07d%s" % (seq, orig, rng.choice(["DUPL", "WRNG", "FRAD"])))
            continue
        a, b = rng.choice(codes), rng.choice(codes)
        if k % 41 == 0:
            b = a
        if k % 53 == 0:
            b = 9998                               # no such bank
        amount = rng.choice([rng.randrange(1, 100000), rng.randrange(1, 10000000), rng.randrange(1, 60000000), rng.randrange(1, 3000000000)])
        prio = rng.choice([1, 1, 2, 3])
        lines.append("P%07d%04d%04d%011d%d%s" % (seq, a, b, amount, prio, "REF%05d" % k))
        sent_seqs.append(seq)
    # What should not get through VALIDATE.
    lines[7] = "P" + "00000A7" + lines[7][8:]
    lines[15] = "Q" + lines[15][1:]
    lines[23] = lines[23][:8] + "0000" + lines[23][12:]             # from bank 0
    lines[31] = lines[31][:16] + "00000000000" + lines[31][27:]     # nothing to pay
    lines[39] = lines[39][:27] + "7" + lines[39][28:]               # no such priority
    lines[47] = "R" + lines[47][1:8] + "000000A" + "XXXX"
    lines[55] = ""
    lines[63] = "P" + lines[63][1:8] + "12X4" + lines[63][12:]
    put("clearing", "data", "instructions.txt", "".join(l.rstrip(" ") + "\n" for l in lines))

    index = {b["code"]: i for i, b in enumerate(banks)}
    n = len(banks)
    gross = [[0] * n for _ in range(n)]
    log = []          # [seq, from, to, amount, live]
    held = []
    advices, rejects = [], []
    cnt = {"read": 0, "accepted": 0, "late": 0, "returned": 0, "refused": 0, "invalid": 0}

    def advice(seq, kind, result, f, t, amount, fee):
        advices.append("%07d %s %s %04d %04d %011d %07d\n" % (seq, kind, result.ljust(6), f, t, amount, fee))

    def fee_for(amount):
        for (upto, rate, lo, hi) in tiers:
            if amount <= upto:
                fee = int((D(amount) * rate).quantize(D("1"), ROUND_HALF_UP))
                return max(lo, min(hi, fee))
        raise AssertionError("no tier")

    def position(f, amount, fee):
        b = banks[f]
        return b["out"] + b["fees"] + amount + fee - b["in"]

    def place(seq, f, t, amount, fee):
        assert len(log) < 500
        banks[f]["out"] += amount
        banks[t]["in"] += amount
        gross[f][t] += amount
        banks[f]["fees"] += fee
        banks[f]["sent"] += 1
        log.append([seq, f, t, amount, True])

    for raw in lines:
        cnt["read"] += 1
        r = raw.ljust(36)[:36]
        kind, seq_s, body = r[0], r[1:8], r[8:36]

        def turn_away(seq, kind_shown):
            rejects.append(raw.rstrip(" ") + "\n")
            cnt["invalid"] += 1
            advice(seq, kind_shown, "BAD", 0, 0, 0, 0)

        if not (seq_s.isdigit() and int(seq_s) >= 1):
            turn_away(0, "?")
            continue
        seq = int(seq_s)
        if kind == "P":
            fs, ts, amt, prio = body[0:4], body[4:8], body[8:19], body[19]
            ok = fs.isdigit() and ts.isdigit() and amt.isdigit() and prio.isdigit() and int(fs) >= 1 and int(ts) >= 1 and int(amt) >= 1 and 1 <= int(prio) <= 3
            if not ok:
                turn_away(seq, "P")
                continue
            fc, tc, amount, prio = int(fs), int(ts), int(amt), int(prio)
            f, t = index.get(fc), index.get(tc)
            if f is None or t is None:
                cnt["refused"] += 1
                advice(seq, "P", "NOBANK", fc, tc, amount, 0)
                continue
            if f == t:
                cnt["refused"] += 1
                advice(seq, "P", "SELF", fc, tc, amount, 0)
                continue
            fee = fee_for(amount)
            if banks[f]["status"] == "S" or banks[t]["status"] == "S":
                cnt["refused"] += 1
                advice(seq, "P", "SUSP", fc, tc, amount, 0)
                continue
            if position(f, amount, fee) > banks[f]["cap"]:
                if prio == 1 and len(held) < 50:
                    held.append((seq, f, t, amount, fee))
                    advice(seq, "P", "HELD", fc, tc, amount, fee)
                else:
                    cnt["refused"] += 1
                    advice(seq, "P", "CAP", fc, tc, amount, 0)
                continue
            place(seq, f, t, amount, fee)
            cnt["accepted"] += 1
            advice(seq, "P", "OK", fc, tc, amount, fee)
        elif kind == "R":
            orig = body[0:7]
            if not (orig.isdigit() and int(orig) >= 1):
                turn_away(seq, "R")
                continue
            found = None
            for entry in log:
                if entry[0] == int(orig):
                    found = entry
            if found is None:
                cnt["refused"] += 1
                advice(seq, "R", "NOORIG", 0, 0, 0, 0)
                continue
            if not found[4]:
                cnt["refused"] += 1
                advice(seq, "R", "TWICE", 0, 0, 0, 0)
                continue
            _, f, t, amount, _ = found
            banks[f]["out"] -= amount
            banks[t]["in"] -= amount
            gross[f][t] -= amount
            found[4] = False
            cnt["returned"] += 1
            advice(seq, "R", "RETURN", banks[f]["code"], banks[t]["code"], amount, 0)
        else:
            turn_away(seq, "?")

    for (seq, f, t, amount, fee) in held:
        if position(f, amount, fee) > banks[f]["cap"]:
            cnt["refused"] += 1
            advice(seq, "P", "CAP", banks[f]["code"], banks[t]["code"], amount, 0)
        else:
            place(seq, f, t, amount, fee)
            cnt["late"] += 1
            advice(seq, "P", "LATE", banks[f]["code"], banks[t]["code"], amount, fee)

    tot_out = sum(b["out"] for b in banks)
    tot_fees = sum(b["fees"] for b in banks)
    assert tot_out == sum(b["in"] for b in banks) == sum(sum(row) for row in gross)
    settlement = b""
    for b in banks:
        net = b["in"] - b["out"] - b["fees"]
        direction = "R" if net > 0 else ("P" if net < 0 else "N")
        settlement += (("%04d" % b["code"]) + b["name"] + direction).encode() + packed(abs(net), 13, 0, signed=False) \
            + packed(b["fees"], 9, 0, signed=False) + ("%05d" % b["sent"]).encode()
    assert len(settlement) == 32 * n
    bilateral = []
    owing = 0
    for i in range(n):
        for j in range(i + 1, n):
            d = gross[i][j] - gross[j][i]
            if d > 0:
                bilateral.append("%04d %04d %013d\n" % (banks[i]["code"], banks[j]["code"], d))
            elif d < 0:
                bilateral.append("%04d %04d %013d\n" % (banks[j]["code"], banks[i]["code"], -d))
            owing += abs(d)
    out = [
        "BANKS %02d" % n,
        "TIERS %d" % len(tiers),
        "READ %s ACCEPTED %s LATE %s" % (shown(cnt["read"], 7), shown(cnt["accepted"], 7), shown(cnt["late"], 7)),
        "RETURNED %s REFUSED %s INVALID %s" % (shown(cnt["returned"], 7), shown(cnt["refused"], 7), shown(cnt["invalid"], 7)),
        "SENT      %s" % shown(tot_out, 15, 0, True),
        "FEES      %s" % shown(tot_fees, 15, 0, True),
        "PAIRS %s OWING %s" % (shown(len(bilateral), 7), shown(owing, 15, 0, True)),
        "THE POSITIONS PROVE",
    ]
    put("clearing", "expected", "advices.txt", "".join(advices))
    put("clearing", "expected", "rejects.txt", "".join(rejects))
    put("clearing", "expected", "settlement.dat", settlement)
    put("clearing", "expected", "bilateral.txt", "".join(bilateral))
    put("clearing", "expected", "stdout.txt", "".join(o + "\n" for o in out))
    put("clearing", "expected", "exit.txt", "%d\n" % (4 if cnt["invalid"] else 0))
    return cnt


if __name__ == "__main__":
    interest()
    ledger()
    print("clearing:", clearing())
    print("written under systems/*/data and systems/*/expected")
