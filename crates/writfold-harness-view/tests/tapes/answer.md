# Why Auto still asks you ✅

`Shift+Tab` switches between **Auto** and **Confirm**. Neither is *unattended*: a call that leaves the sandbox asks in both.

## What each mode asks for

| Operation | Auto | Confirm | Held approvals |
|---|---|---|---:|
| Reading files | automatic | automatic | – |
| Editing files | automatic | asks | 2 |
| `run`, sandboxed | automatic | asks | 14 |
| `push`, `gh pr create` | asks | asks | 0 |

### What the guide says

> An approval is held for one call, for one command line in this session, or not at all. A rule's deny is never a box.

1. Answer the box once with **for this session**.
2. Or write a rule, so nobody is asked:
   - add `origin` to `allow` in `.writfold/harness.toml`
   - [the fields are in the guide](https://writfold.dev/guide/harness.html)

```toml
[publish]
allow = ["origin"]    # the remotes a push may name
```

---

- [x] the mode was read from the session, not guessed
- [ ] the rule is not written yet
