//! Splits a shell line into its simple commands, as far as the policy's examples need.

/// The simple commands of `line`, each a non-empty list of words. The line splits on `;`, `|`,
/// `&` and new lines outside quotes; quotes are taken off.
#[must_use]
pub fn split(line: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() || matches!(c, ';' | '|' | '&') => {
                if let (Some(done), Some(command)) = (word.take(), commands.last_mut()) {
                    command.push(done);
                }
                if matches!(c, ';' | '|' | '&' | '\n') {
                    commands.push(Vec::new());
                }
            }
            Some(_) | None => word.get_or_insert_default().push(c),
        }
    }
    if let (Some(done), Some(command)) = (word, commands.last_mut()) {
        command.push(done);
    }
    commands.retain(|command: &Vec<String>| !command.is_empty());
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_commands_and_words() {
        assert_eq!(
            split("git commit -m 'a; b' && git push|cat\nls ''"),
            [
                vec!["git", "commit", "-m", "a; b"],
                vec!["git", "push"],
                vec!["cat"],
                vec!["ls", ""],
            ]
        );
        assert_eq!(split(" ; "), Vec::<Vec<String>>::new());
    }
}
