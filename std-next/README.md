# The new standard library

std written in the reset language (`docs/spec/`). The reset road (`board build --reset`,
`crates/netsmith-pipeline/src/reset.rs`) loads this folder as the module root `std`
(`std::env`, `std::sources`, `std::parts::passive`) and `catalogs/` as std's catalogs;
`NETSMITH_RESET_STD` names another checkout to read it from. Today's `std/` is the old
language's and the old pipeline still reads it. At the switch this folder becomes `std/`, and
`catalogs/` replaces `data/jlcpcb/catalog/`.

It is ported in the order of `docs/research/std-interface-proposal.md` section 3. Written so far:
`env.nsm`, `sources.nsm`, `logic.nsm`, `bus.nsm`, `radio.nsm`, and in `parts/` `passive.nsm`,
`diode.nsm`, `transistor.nsm`, `regulator.nsm`, `switch.nsm`, `logic.nsm`, `connector.nsm`,
`mechanical.nsm` and `mcu.nsm` (steps 1 to 9), and in `mfg/` `jlcpcb.nsm`, `jlcpcb_buildups.nsm`
and `acme.nsm` (step 10), the processes, which provide the built-in `Process` (P9). A rule the spec cannot say yet is a
`// gap (page N):` comment where it belongs, listed in [GAPS.md](GAPS.md).

The catalogs are today's rows (`data/jlcpcb/catalog/<family>.csv`) in page 08's format: each
row's `source` word for word, its LCSC code and class from `data/offers/lcsc.csv`, and its
manufacturer the brand its row's notes name. `crates/netsmith-realize/tests/std_next.rs` holds
them to today's files and gives every definition a test board.
