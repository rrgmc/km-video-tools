//! macOS: a fatal error goes into a dialog when nobody can read standard error.

/// Shows a fatal error where standard error cannot be read, and does nothing where it can.
pub(super) fn show_fatal(error: &anyhow::Error) {
    use std::io::IsTerminal as _;

    // Already readable, so a dialog would be a second copy of a message somebody is looking at.
    if std::io::stderr().is_terminal() {
        return;
    }
    show(&described(error));
}

/// The whole chain, one cause per line, capped.
///
/// **The chain and not just the outermost sentence**, because the outer ones here are written for a
/// person and the inner one is what actually happened — `binding 127.0.0.1:8181` above
/// `Address already in use` is the pair that identifies the fault. Capped because an error is not a
/// log and a dialog is not a window somebody can scroll.
fn described(error: &anyhow::Error) -> String {
    const LIMIT: usize = 600;

    let mut said = String::new();
    for cause in error.chain() {
        if !said.is_empty() {
            said.push_str("\n\n");
        }
        said.push_str(&cause.to_string());
        if said.len() >= LIMIT {
            break;
        }
    }
    if said.chars().count() > LIMIT {
        said = said.chars().take(LIMIT).collect::<String>() + "…";
    }
    said
}

/// Puts one sentence on the screen through `osascript`, and waits for it to be dismissed.
///
/// **Waited on rather than spawned.** The caller is on its way out of `main`, and a dialog belonging
/// to a process that has already exited goes with it.
fn show(said: &str) {
    use std::process::{Command, Stdio};

    let script = format!(
        r#"display dialog "{}" with title "{}" buttons {{"OK"}} default button "OK" with icon stop"#,
        applescript(said),
        applescript(crate::server::APP_NAME),
    );

    let _ = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Escapes a string for an AppleScript literal.
///
/// Backslash first and then the quote, which is the order that matters: escaping the quote first
/// would put a backslash in front of it that the next pass would then escape again.
fn applescript(value: &str) -> String {
    value.replace('\\', r"\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path with a quote in it must not end the literal it is inside.
    ///
    /// The failure this pins is not a mangled dialog: an unbalanced quote makes the whole script
    /// unparseable, so the report of last resort is the thing that fails to appear.
    #[test]
    fn a_quote_in_the_message_cannot_end_the_script() {
        let said = applescript(r#"no folder at C:\a\"b" — really"#);
        assert!(!said.contains(r#"""#) || said.contains(r#"\""#));
        assert_eq!(said, r#"no folder at C:\\a\\\"b\" — really"#);
    }

    /// The chain is joined, and a long one is cut rather than shown whole.
    #[test]
    fn every_cause_is_said_and_a_long_one_is_cut() {
        let error = anyhow::anyhow!("Address already in use").context("binding 127.0.0.1:8181");
        let said = described(&error);
        assert!(said.contains("binding 127.0.0.1:8181"), "{said}");
        assert!(said.contains("Address already in use"), "{said}");

        let long = anyhow::anyhow!("x".repeat(5_000));
        assert!(described(&long).chars().count() <= 601);
    }
}
