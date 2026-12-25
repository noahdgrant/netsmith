## How to read the examples

The language itself is in the spec (`docs/spec/`, linked from the index): each construct once, with its rules and its messages. This guide shows how to use it: the tutorial, the standard library's parts, the physical file, projects and the commands. Where a chapter uses a construct, it names the spec's page that defines it.

Every block marked `nsm` in this guide is a complete file, and the test `crates/netsmith-tools/tests/guide.rs` runs each one. The words after `nsm` say what the block promises:

- `nsm` alone checks: the file is a program of the language, with no error of the checker.
- `nsm solve` builds, as `netsmith board build` does: netsmith checks the file, picks the parts, and writes the schematic. With `report`, the next `text` block is the board report the command prints. With `warns`, the next `text` block is the guideline warnings, one per line, as they follow `warning: `. With `notes`, it is the notes about a net whose tracks are a lower bound, as they follow `note: `. With `place`, the board also places with no finding of the placement check, and with `place refused` the next `text` block is the findings that stop `fab`.
- `nsm fails` does not build, and the next `text` block is the exact message.
- `nsm-physical` right after an `nsm` block is that board's physical file (`main.physical.nsm` beside `main.nsm`), and the block above it is built with it.
- `nsm-fragment` is a piece of a file, and is not run.
- `csv file=catalogs/resistor.csv set=mine` is a catalog file of the project, beside its sources: the `nsm` blocks that say `catalogs=mine` are built with its rows added to std's. `csv fails` is a file that does not load, and the next `text` block is the message.
- `module=src::power` makes a block a file of the project that other blocks import (`import src::power::Supply`).
- `file=examples/led.nsm` makes the block equal that file of the repository.

Every complete example is also in the layout of `netsmith project fmt`, and lints clean with `netsmith project lint` unless it says `lints`: then the next `text` block is what the linter finds.

To run an example, save it as `main.nsm` and build it:

```sh
netsmith board build main.nsm --out out
```

`build` checks the file, picks its parts, and writes a KiCad schematic. In the netsmith source repository, `cargo run -p netsmith-cli -- board build main.nsm` does the same.
