# Contributing to pdf-forms

## Development setup

```sh
git clone https://github.com/fastyoke/pdf-forms
cd pdf-forms
cargo test
```

Rust 1.88+ (edition 2024) required.

## Running tests

```sh
cargo test          # all tests
cargo test acroform # one suite
```

## Code style

```sh
cargo fmt           # format
cargo clippy -- -D warnings  # lint
```

## Filing issues

Use [GitHub Issues](https://github.com/fastyoke/pdf-forms/issues). For security issues, email oss@fastyoke.io.

## lopdf attribution

The `src/` directory contains a vendored fork of lopdf 0.42.0 (MIT). lopdf internals
are `pub(crate)` only — the pdf-forms public API is the builder layer above them.
