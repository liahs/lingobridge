# Contributing

Issues and pull requests are welcome.

- Follow the install steps in the [README](README.md).
- Run `cargo fmt` and `cargo test --release` before opening a pull request.
- Keep changes small and say how you tested them, including your distribution and GPU.
- For speed or accuracy changes, include `bench` results before and after.
- Never attach recordings of other people to an issue.

The rules in [AGENTS.md](AGENTS.md) apply to human contributors too. Contributions are accepted
under the licence of the file they change.

## Releasing

For maintainers.

1. Raise `version` in `Cargo.toml` and run `cargo build --release`, which updates `Cargo.lock`.
2. Add a section for that version at the top of [CHANGELOG.md](CHANGELOG.md), such as `## 0.2.0`.
3. Commit, push to `main` and wait for CI to pass.
4. On GitHub, open **Actions > Release > Run workflow**.

| Change | Example |
|---|---|
| Only bug fixes | 0.1.0 → 0.1.1 |
| New features, or something that behaves differently | 0.1.0 → 0.2.0 |
| Stable enough that people can rely on it | 1.0.0 |

Versions starting with `0.` are published as pre-releases.
