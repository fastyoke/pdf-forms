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

## Sign your commits

Every commit needs a sign-off. It says that you wrote the change, or otherwise
have the right to submit it, as set out in the
[Developer Certificate of Origin](DCO):

```sh
git commit -s
```

That adds a `Signed-off-by` line with your name and email. To add it to commits
you already made:

```sh
git rebase --signoff origin/main
```

If you used an AI tool, the sign-off is still yours: you are the one who
certifies the change.

There is no other agreement to sign. Your contribution is licensed under the
same terms as the project, stated in the License section of the
[README](README.md), without any additional terms or conditions.

## Filing issues

Use [GitHub Issues](https://github.com/fastyoke/pdf-forms/issues). For security problems, see [SECURITY.md](SECURITY.md).

## lopdf attribution

The `src/` directory contains a vendored fork of lopdf 0.42.0 (MIT). lopdf internals
are `pub(crate)` only — the pdf-forms public API is the builder layer above them.
