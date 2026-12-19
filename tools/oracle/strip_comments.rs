//! The comment stripper that the two conformance runners share:
//! `iapyx/tests/elaboration_conformance.rs` and
//! `iapyx-syntax/tests/conformance.rs` include this file with `#[path]`.

/// The text without its comments, a line break kept where one was.
pub fn strip_comments(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        clean.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    if next == '\n' {
                        clean.push('\n');
                    }
                    previous = next;
                }
            }
            _ => clean.push(character),
        }
    }
    clean
}
