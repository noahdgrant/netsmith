//! Which definitions provide each generic (page 06, 4.4; WP5).

use std::collections::BTreeMap;

use crate::ids::DefId;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderIndex {
    /// generic -> its providers, in the project's order of preference of listing (13 4.4.3).
    pub providers: BTreeMap<DefId, Vec<DefId>>,
}

impl ProviderIndex {
    pub fn of(&self, generic: DefId) -> &[DefId] {
        self.providers.get(&generic).map_or(&[], Vec::as_slice)
    }
}
