//! The E-series of resistor and capacitor values (IEC 60063).

/// An E-series: the values of one decade that a tolerance class is built on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Series {
    E12,
    E24,
    E96,
}

impl Series {
    /// `E12`, `E24` or `E96`, in any case.
    pub fn parse(word: &str) -> Option<Series> {
        match word.trim().to_ascii_uppercase().as_str() {
            "E12" => Some(Series::E12),
            "E24" => Some(Series::E24),
            "E96" => Some(Series::E96),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Series::E12 => "E12",
            Series::E24 => "E24",
            Series::E96 => "E96",
        }
    }

    /// The values of one decade, from 1.0 up to but not including 10, as the standard
    /// writes them (IEC 60063).
    fn decade(self) -> &'static [&'static str] {
        match self {
            Series::E12 => &[
                "1.0", "1.2", "1.5", "1.8", "2.2", "2.7", "3.3", "3.9", "4.7", "5.6", "6.8", "8.2",
            ],
            Series::E24 => &[
                "1.0", "1.1", "1.2", "1.3", "1.5", "1.6", "1.8", "2.0", "2.2", "2.4", "2.7", "3.0",
                "3.3", "3.6", "3.9", "4.3", "4.7", "5.1", "5.6", "6.2", "6.8", "7.5", "8.2", "9.1",
            ],
            Series::E96 => &[
                "1.00", "1.02", "1.05", "1.07", "1.10", "1.13", "1.15", "1.18", "1.21", "1.24",
                "1.27", "1.30", "1.33", "1.37", "1.40", "1.43", "1.47", "1.50", "1.54", "1.58",
                "1.62", "1.65", "1.69", "1.74", "1.78", "1.82", "1.87", "1.91", "1.96", "2.00",
                "2.05", "2.10", "2.15", "2.21", "2.26", "2.32", "2.37", "2.43", "2.49", "2.55",
                "2.61", "2.67", "2.74", "2.80", "2.87", "2.94", "3.01", "3.09", "3.16", "3.24",
                "3.32", "3.40", "3.48", "3.57", "3.65", "3.74", "3.83", "3.92", "4.02", "4.12",
                "4.22", "4.32", "4.42", "4.53", "4.64", "4.75", "4.87", "4.99", "5.11", "5.23",
                "5.36", "5.49", "5.62", "5.76", "5.90", "6.04", "6.19", "6.34", "6.49", "6.65",
                "6.81", "6.98", "7.15", "7.32", "7.50", "7.68", "7.87", "8.06", "8.25", "8.45",
                "8.66", "8.87", "9.09", "9.31", "9.53", "9.76",
            ],
        }
    }

    /// Every value of the series from 1 ohm up to 9.76 Mohm, rising. A value is the nearest
    /// double to its decimal digits, so `3.3` times 100 is exactly 330.
    pub fn resistances(self) -> Vec<f64> {
        self.values(0..=6)
    }

    /// The values of the decades `10^exp` for each `exp` given, rising.
    pub fn values(self, decades: std::ops::RangeInclusive<i32>) -> Vec<f64> {
        decades
            .flat_map(|exp| {
                self.decade().iter().map(move |m| {
                    format!("{m}e{exp}")
                        .parse::<f64>()
                        .expect("a table entry is a number")
                })
            })
            .collect()
    }

    /// The series a part whose definition offers `offered` (its `#[series(...)]`, ADR 0125) is
    /// given values of, when the project states this one: this one if it is offered, else the
    /// finest offered series coarser than it (a project on E96 gives a capacitor that offers
    /// E12 and E24 its E24 values), else none.
    pub fn within(self, offered: &[Series]) -> Option<Series> {
        if offered.contains(&self) {
            return Some(self);
        }
        offered
            .iter()
            .copied()
            .filter(|s| s.rank() < self.rank())
            .max_by_key(|s| s.rank())
    }

    /// Coarsest first.
    fn rank(self) -> u8 {
        match self {
            Series::E12 => 0,
            Series::E24 => 1,
            Series::E96 => 2,
        }
    }

    /// The tolerance the series is made for (IEC 60063): E12 10%, E24 5%, E96 1%. A part of a
    /// project's own catalog that the solver makes of a series has it.
    pub fn tolerance_percent(self) -> f64 {
        match self {
            Series::E12 => 10.0,
            Series::E24 => 5.0,
            Series::E96 => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_series_have_their_standard_number_of_values_in_each_decade() {
        assert_eq!(Series::E12.decade().len(), 12);
        assert_eq!(Series::E24.decade().len(), 24);
        assert_eq!(Series::E96.decade().len(), 96);
        let v = Series::E24.resistances();
        assert_eq!(v.len(), 24 * 7);
        assert!(v.windows(2).all(|w| w[0] < w[1]), "rising");
        assert!(v.contains(&330.0) && v.contains(&2200.0) && v.contains(&9.1e6));
    }
}
