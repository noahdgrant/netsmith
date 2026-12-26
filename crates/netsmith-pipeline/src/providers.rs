//! The provider that stands in the place of each use of a generic (ADR 0068), as the build tells
//! it: the resolve chooses it, and [`ProviderNote`] is what a board says of the choice.

/// What was decided for one use of a generic: which provider stands in its place, and the
/// providers tried before it that were passed over, each with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderNote {
    /// The path of the use from the board: `rf`, or `antenna.rf` inside a module.
    pub path: String,
    /// The generic's name (`CoaxReceptacle`).
    pub generic: String,
    /// The provider's name (`AcmeMicroCoax`).
    pub chosen: String,
    /// The providers that were tried and failed, in the order they were tried, with the first
    /// diagnostic of the closest trial that used each.
    pub passed_over: Vec<(String, String)>,
    /// How many providers are in scope.
    pub candidates: usize,
}

impl ProviderNote {
    /// The line a build prints, in the style of ADR 0057: what was picked and what was passed
    /// over, and why.
    pub fn line(&self) -> String {
        let mut line = format!(
            "{} is a {}: picked {}",
            self.path, self.generic, self.chosen
        );
        if !self.passed_over.is_empty() {
            let passed: Vec<String> = self
                .passed_over
                .iter()
                .map(|(name, why)| format!("{name} ({why})"))
                .collect();
            line.push_str(&format!("; passed over {}", passed.join(", ")));
        }
        line
    }
}
