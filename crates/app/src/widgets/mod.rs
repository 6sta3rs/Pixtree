//! Kolory, tekst, ikony i przyciski dokładnie jak w projekcie.
mod colors;
mod controls;
mod logos;
mod shapes;
mod text;
mod time;

pub use colors::*;
pub use controls::*;
pub use logos::*;
pub use shapes::*;
pub use text::*;
pub use time::*;

#[cfg(test)]
mod tests {
    use super::time::civil;
    use super::*;
    use crate::icons::ICONS;
    #[test]
    fn dates_and_elide() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20806), (2026, 12, 19));
        assert_eq!(elide("abcdef", 10.0, 4.0 * 10.0 * CW + 0.1), "abc…");
        assert!(ICONS.iter().all(|i| i.iter().all(|r| r.len() == i[0].len())));
    }
}
