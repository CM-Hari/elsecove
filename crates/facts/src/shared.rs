//! Things that other parts have as well, kept together here so that they can be merged.
use base::machine::{Kind, MOST, Machine};

/// Puts text into a shell command so that it stays text, in any login shell. A quote mark and a backslash go between double quotes.
/// The usual '\'' is not enough: the fish shell reads \' inside single quotes as a quote mark, and the rest of the text would run.
pub fn quote(text: &str) -> String {
    let inside: String = text
        .chars()
        .map(|c| match c {
            '\'' => r#"'"'"'"#.into(),
            '\\' => r#"'"\\"'"#.into(),
            c => c.to_string(),
        })
        .collect();
    format!("'{inside}'")
}

/// The older way of the original, still used for the scripts that it sends this way.
pub fn plain_sh(script: &str) -> String {
    format!("sh -c '{}'", script.replace('\'', r"'\''"))
}

/// What a command said, and how it ended in the original's words: a number, or `null` when it was cut off.
pub struct Said {
    pub out: String,
    pub code: String,
    pub kind: Kind,
}

/// Runs a command that only reads. A machine that cannot be asked says nothing, and its result is 255, as with the ssh program.
pub async fn ask(machine: &dyn Machine, command: &str) -> Said {
    match machine.run(command, None, MOST).await {
        Ok(o) => Said { out: String::from_utf8_lossy(&o.out).into_owned(), code: o.code.map_or("null".into(), |c| c.to_string()), kind: Kind::Other },
        Err(fault) => Said { out: String::new(), code: "255".into(), kind: fault.kind },
    }
}
