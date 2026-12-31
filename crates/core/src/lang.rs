//! Interface language. Polish until `set` is called, so library tests read the original texts.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static EN: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

pub fn en() -> bool {
    EN.load(Relaxed) || FORCED.get()
}

thread_local! {
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Runs `f` with English texts on this thread only.
pub fn in_english<T>(f: impl FnOnce() -> T) -> T {
    let was = FORCED.replace(true);
    let r = f();
    FORCED.set(was);
    r
}

/// Values of the `lang` setting in okno.json.
pub const SYSTEM: u8 = 0;
pub const POLISH: u8 = 1;
pub const ENGLISH: u8 = 2;

/// Anything that is not Polish gets English.
fn use_english(choice: u8, system_language: u16) -> bool {
    match choice {
        POLISH => false,
        ENGLISH => true,
        _ => system_language & 0x3ff != 0x15,
    }
}

/// Czy „systemowy” daje angielski, niezależnie od tego, co jest wybrane teraz.
pub fn system_english() -> bool {
    // SAFETY: a parameterless Windows call that only reads the user's settings.
    use_english(SYSTEM, unsafe { GetUserDefaultUILanguage() })
}
pub fn set(choice: u8) {
    // SAFETY: a parameterless Windows call that only reads the user's settings.
    let system = unsafe { GetUserDefaultUILanguage() };
    EN.store(use_english(choice, system), Relaxed);
}

/// `tr!("Skanuj", "Scan")` gives the text in the current language.
#[macro_export]
macro_rules! tr {
    ($pl:literal, $en:literal $(,)?) => {
        if $crate::lang::en() {
            $en
        } else {
            $pl
        }
    };
}

/// Like `format!`, with one format string per language and the same arguments.
#[macro_export]
macro_rules! trf {
    ($pl:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::lang::en() {
            format!($en $(, $($arg)*)?)
        } else {
            format!($pl $(, $($arg)*)?)
        }
    };
}

/// Właściwe słowo dla liczby: `trn!(n, "dysk", "dyski", "dysków"; "disk", "disks")`.
#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $few:literal, $many:literal; $en_one:literal, $en_many:literal $(,)?) => {
        if $crate::lang::en() {
            if $n == 1 {
                $en_one
            } else {
                $en_many
            }
        } else {
            $crate::plural($n, $one, $few, $many)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_and_macros() {
        assert!(!use_english(SYSTEM, 0x0415), "Polish Windows");
        assert!(use_english(SYSTEM, 0x0407), "German Windows gets English");
        assert!(!use_english(POLISH, 0x0409) && use_english(ENGLISH, 0x0415));
        // tests run in parallel, so the global stays Polish here
        let n = 3;
        assert_eq!(crate::tr!("tak", "yes"), "tak");
        assert_eq!(crate::trf!("{n} z {}", "{n} of {}", 5), "3 z 5");
    }
}
