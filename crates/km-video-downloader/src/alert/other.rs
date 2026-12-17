//! Every platform but macOS: nothing to show, and Windows has no dialog for the reason
//! [`crate::alert`] gives.

/// Does nothing.
pub(super) fn show_fatal(_error: &anyhow::Error) {}
