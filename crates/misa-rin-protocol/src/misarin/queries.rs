//! Read-only async protocol queries.

use super::*;
use bern::prelude::*;

#[queries]
pub trait Queries {
    /// Search installed system fonts by case-insensitive substring; returns a bounded list
    /// (always including the active font when the query is empty) so FontPicker stays instant.
    #[reads(text_tool)]
    fn search_fonts(&self, query: String, answer: Answer<Vec<NamedOption>>);
    /// Search all built-in studio commands, tools, filters, and enabled plugin menu actions.
    #[reads(
        preferences,
        features,
        plugins,
        active_layer_is_3d,
        active_scene3d,
        keymap,
        can_undo,
        can_redo,
        selection
    )]
    fn search_commands(&self, query: String, answer: Answer<Vec<CommandPaletteEntry>>);
    /// Query the in-memory `bern::logs` ring buffer by level, keyword, and tail limit.
    #[reads(runtime_log_revision, runtime_log_level)]
    fn runtime_logs(
        &self,
        level: RuntimeLogLevel,
        keyword: String,
        limit: i64,
        answer: Answer<RuntimeLogSnapshot>,
    );
}
