//! Language colours. Eight categorical slots in a fixed, colour-blind-checked order;
//! a language keeps its slot by its rank in the report, and anything past the eighth
//! language folds into a neutral "Other".

pub const SLOTS: usize = 8;

/// Slot colours for a light surface.
pub const LIGHT: [&str; SLOTS] =
    ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"];
/// The same hues stepped for a dark surface (also used in the terminal).
pub const DARK: [&str; SLOTS] =
    ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"];

pub const OTHER_LIGHT: &str = "#a3a3a3";
pub const OTHER_DARK: &str = "#7a7a7a";

/// The colour slot for the language ranked `rank` (0 = most code) out of `count` languages.
/// With more than eight languages the eighth slot becomes "Other", so ranks 7+ get `None`.
pub fn slot(rank: usize, count: usize) -> Option<usize> {
    if count <= SLOTS || rank < SLOTS - 1 { (rank < SLOTS).then_some(rank) } else { None }
}

/// `"#257de0"` -> `(37, 125, 224)`.
pub fn rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    let part = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    (part(0), part(2), part(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_fold_into_other_past_eight() {
        assert_eq!(slot(0, 3), Some(0));
        assert_eq!(slot(7, 8), Some(7));
        assert_eq!(slot(6, 12), Some(6));
        assert_eq!(slot(7, 12), None);
        assert_eq!(slot(11, 12), None);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(rgb("#257de0"), (37, 125, 224));
        assert_eq!(rgb("ffffff"), (255, 255, 255));
    }
}
