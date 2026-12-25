//! The support code of the `netsmith` command line, apart from the stage crates that do the work:
//! the scaffold of a new project (`init`), the findings the commands print (`findings`), the
//! comparison and parity checks of a ported board (`compare`, `parity`, `reference_table`, the
//! `port*` files), the import of a KiCad board's copper into a routes file (`routes_import`) and
//! the comparison of two boards' copper (`copper`), the DXF command (`dxf`), the symbol gallery
//! the part draft, and a footprint rebuilt from Gerber files (`gerber_footprint`). The commands themselves are `netsmith-cli`; the tests that start the
//! binary are there, and the tests of this code, with the board tests that use it, are here.

pub mod case_import;
pub mod compare;
pub mod copper;
pub mod dxf;
pub mod findings;
pub mod footprint_diff;
pub mod gerber_footprint;
pub mod init;
pub mod parity;
pub mod part_draft;
pub mod port;
pub mod port_skeleton;
pub mod port_tables;
pub mod reference_table;
pub mod routes_import;
pub mod symbol_gallery;

/// The language a tool that writes source writes it in (`docs/research/switch-plan.md`, J): the
/// old language, the default, or the reset language of `docs/spec`, which the hidden `--reset`
/// flag of the command asks for. It goes when the old road goes, and the reset form is then the
/// only one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Old,
    Reset,
}
