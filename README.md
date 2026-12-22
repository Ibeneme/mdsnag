# mdsnag

**Finds broken local links, images and heading anchors in Markdown. Works offline.**

[![CI](https://github.com/Ibeneme/mdsnag/actions/workflows/ci.yml/badge.svg)](https://github.com/Ibeneme/mdsnag/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```console
$ mdsnag
README.md:3  docs/setup.md#install  no such heading
README.md:4  docs/api.md  not found
README.md:5  docs/Logo.png  wrong letter case, the name is logo.png

3 local links checked in 2 Markdown files, 3 broken.
```

You renamed a file or reworded a heading, and now the README points nowhere. `mdsnag` finds those links in a moment.

- **Checks files, images and `#headings`**, using the same heading rules as GitHub.
- **Catches wrong letter case**, which works on a Mac but not on GitHub.
- **No network**, so it never fails because some website was down.

## Install

You need [Rust 1.85 or newer](https://rustup.rs). It is one small program with no other crates.

```sh
cargo install --locked --git https://github.com/Ibeneme/mdsnag
```

## Usage

```sh
mdsnag                        # check every Markdown file here
mdsnag docs                   # check one folder
```

### In GitHub Actions

```yaml
- uses: actions/checkout@v4
- run: cargo install --locked --git https://github.com/Ibeneme/mdsnag
- run: mdsnag
```

Exit codes: `0` fine, `1` problems found, `2` something went wrong.

## What it skips

- Web links. For those, use [lychee](https://github.com/lycheeverse/lychee).
- Links that point outside the folder being checked.
- Links inside code blocks and HTML comments.
- `node_modules`, `target`, `vendor`, `dist`, `build`, `venv` and hidden folders, except `.github`.

## Related tools

- [git-grump](https://github.com/Ibeneme/git-grump) grades your commit messages, and grumbles about the bad ones
- [envowed](https://github.com/Ibeneme/envowed) finds undocumented environment variables
- [casetrap](https://github.com/Ibeneme/casetrap) finds file name case mistakes that break on Linux
- [git-stray](https://github.com/Ibeneme/git-stray) finds work that exists only on your computer
- [git-heavy](https://github.com/Ibeneme/git-heavy) finds what makes a repository big
- [localegap](https://github.com/Ibeneme/localegap) finds missing translations

## Contributing

Bug reports and pull requests are welcome. Please run this first:

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

## License

[MIT](LICENSE)
