//! Ekrany programu i rzeczy, o które pyta okno wyboru pliku.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Start,
    Tree,
    Struct,
    Table,
    Types,
    Dups,
    Review,
    Exec,
    Result,
    History,
    Bench,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Scan,
    Move,
    Copy,
    PlanLoad,
    PlanSave,
    Csv,
    Report,
    Rule(usize),
}
