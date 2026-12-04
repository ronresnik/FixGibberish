# Contributing

Bug reports and pull requests are welcome.

## Before you open a pull request

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# Windows code must compile too:
rustup target add x86_64-pc-windows-msvc
cargo clippy -p fixgibberish --target x86_64-pc-windows-msvc -- -D warnings
```

- Keep the core crate (`crates/core`) free of dependencies and I/O.
- Every `unsafe` block needs a `// SAFETY:` comment explaining why it is sound.
- Never log, persist or transmit typed text, and never add network code.

## Contributor license grant

FixGibberish is offered both under the PolyForm Noncommercial License and
under paid commercial licenses (see [COMMERCIAL-LICENSE.md](COMMERCIAL-LICENSE.md)).
For that to stay possible, every contribution has to be licensable in both
ways. **By submitting a contribution (code, documentation, artwork or other
material) you agree that:**

1. You keep the copyright in your contribution, and you grant Ron Resnik and
   anyone he licenses FixGibberish to a perpetual, worldwide, non-exclusive,
   royalty-free, irrevocable license to use, reproduce, modify, distribute,
   sublicense and relicense your contribution under any terms, including the
   PolyForm Noncommercial License and commercial licenses.
2. You grant the same parties a patent license for any patent claims you can
   license that your contribution would otherwise infringe.
3. The contribution is your original work, or you have the right to submit it
   on these terms. If your employer has rights in it, they have agreed.
4. You certify the [Developer Certificate of Origin 1.1](https://developercertificate.org/).
   Sign off each commit with `git commit -s`.

If you can't agree to these terms, please open an issue describing the change
instead of sending code.
