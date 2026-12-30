# Instructions for agents

This repository ports Kimai 2.78.0 to Rust. Read [PLAN.md](PLAN.md) first.

- The specification is the source of Kimai 2.78.0 and the output of a Kimai
  server that runs. Read the PHP file before you port it. The first line of a
  Rust module names the PHP file that it ports.
- Correct a defect of a ported package in the repository of that package, with
  a test there. Do not work around it here.
- Licence: AGPL-3.0-or-later. Keep the copyright notices. Do not copy code
  from here to the MIT repositories. Do not port paid plugins.
- "Kimai" is a trademark: no Kimai name or logo in a page. The product name is
  `constants::SOFTWARE`.
- No secrets, no private code and no binary files in the repository.
- No `unsafe`, and no `unwrap` or `expect` on data of a request.
- Tests use `rstest` and answers recorded from PHP (`tests/recorded/`).
- Git dependencies use `branch = "main"`; `Cargo.lock` records the commits.
- Before a push: `cargo +nightly fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`, and the scripts in
  `compare/`. There is no hosted CI.
