//! Moving a catalog file's `lcsc` and `library` columns into offers (ADR 0143): the reader is
//! [`netsmith_core::migrate`]; this adds a moved file to the old road's catalogs.

pub use netsmith_core::migrate::*;

/// Add the catalog file `file` of `name` to `catalogs` as the migration moves it: a text with the
/// `lcsc` and `library` columns is added without them, with the offers its rows make; one with
/// neither is added as it is. What a test or a tool that holds a catalog in the old format reads
/// it with, as `netsmith project migrate-offers` would write it.
pub fn add_to(
    catalogs: &mut crate::Catalogs,
    name: &str,
    file: &str,
    text: &str,
) -> Result<(), String> {
    let Some(moved) = catalog(file, text)? else {
        return catalogs.add_file(name, file, text);
    };
    catalogs.add_file(name, file, &moved.catalog)?;
    for supplier in netsmith_core::offers::SUPPLIERS {
        let mine: Vec<MovedOffer> = moved
            .offers
            .iter()
            .filter(|o| o.supplier == supplier)
            .cloned()
            .collect();
        if !mine.is_empty() {
            catalogs.add_offers_file(
                supplier,
                &format!("offers/{supplier}.csv"),
                &format!("{OFFERS_HEADER}{}", offer_lines(&mine)),
            )?;
        }
    }
    Ok(())
}
