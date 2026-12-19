Test-only certificates for the crawler's local TLS tests (`src/net/tests.rs`).
They are self-signed, valid for 100 years, and protect nothing: the keys are
public by design and no production code trusts them.

- `good`: for 127.0.0.1; the tests trust it.
- `untrusted`: also for 127.0.0.1, but the tests never trust it.
- `wrong`: trusted by the tests, but names `wrong.test`, not the address.
