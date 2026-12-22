## What changed

**The sign was wrong** in `ledgerlite/book.py`, in `Book.balance()`: both branches added the debit, so an income account read negative.

1. `balance()` subtracts the debit for an account whose normal side is credit.
2. Two tests cover it:
   - `test_income_balance`
   - `test_liability_balance`

Run them with:

```bash
python3 -m ledgerlite.cli book.json income 2026-01-01 2026-02-01
for f in tests/test_*.py; do
    python3 -m unittest "$f"
done
```

| Function | What it does |
|---|---|
| `split_row(line)` | Splits a CSV row into cells; a quoted cell may hold commas and doubled quotes. |
| `join_row(cells)` | The inverse. It quotes a cell only when it must. |