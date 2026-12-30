# Contributing

Issues and pull requests are welcome.

## Before a pull request

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

If you changed what a tool sends to Warracker, also run `tests/live.py` against a test instance (see the README). It cleans up after itself, but do not point it at data you cannot restore.

## Guidelines

- The server only uses Warracker's public HTTP API.
- Anything that deletes must be hard to do by accident.
- Uploads and downloads stay inside the files directory.
- Add a test in `src/tests.rs` for new behaviour and a line in `CHANGELOG.md`.
- Regenerate `docs/tools.md` after changing tools: `python3 scripts/tool-docs.py target/release/warracker-mcp > docs/tools.md`.
- Never put real hosts, credentials or receipts in the repository.

Contributions are accepted under the MIT license of this project. Be kind and stay on topic.
