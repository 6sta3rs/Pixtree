//! Panele pływające nad ekranem.
mod agents;
mod chat;
mod import;
mod plan;
mod plans;
mod talk;

pub(crate) use agents::agent_name;
pub use agents::agents;
pub use plan::plan_panel;
pub(crate) use {chat::chat, import::import_box, plans::plans_popup};
