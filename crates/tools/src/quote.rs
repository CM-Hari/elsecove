//! Puts text into a shell command so that it stays text. Names of files come from other people, so everything here has to hold in any login shell.

/// A quote mark and a backslash go between double quotes. The usual `'\''` is not enough: the fish shell reads `\'` inside single quotes as a
/// quote mark, and the rest of the name would run.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        match c {
            '\'' => out.push_str(r#"'"'"'"#),
            '\\' => out.push_str(r#"'"\\"'"#),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// Characters a terminal takes for pressed keys, such as Ctrl-C and Return. Quotes do not help against those.
pub fn has_keys(text: &str) -> bool {
    text.contains(char::is_control)
}
