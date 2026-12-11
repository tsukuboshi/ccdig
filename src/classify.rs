//! Deciding which user lines are prompts a person typed, folding slash
//! command expansions back into what was typed, and reading what the user
//! answered through a dialog.

pub mod command;
pub mod commit;
pub mod denial;
pub mod human;
pub mod response;
pub mod shell;
pub mod slash;
