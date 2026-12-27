//! Finds the name that somebody probably meant.

/// The name of `known` that is most like `word`, or `None` when none is like it.
#[must_use]
pub fn near<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let most = (word.chars().count() / 3).clamp(1, 3);
    let close = known.into_iter().map(|name| (distance(word, name), name));
    let close = close.filter(|(distance, _)| (1..=most).contains(distance));
    close
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name)
}

/// How many letters to add, remove, replace or swap with the next one.
fn distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=right.len()).collect();
    for (row, &a) in left.iter().enumerate() {
        let mut now = vec![row + 1];
        for (column, &b) in right.iter().enumerate() {
            let replaced = last[column] + usize::from(a != b);
            let mut least = replaced.min(last[column + 1] + 1).min(now[column] + 1);
            let is_swap = row > 0 && column > 0 && a == right[column - 1] && b == left[row - 1];
            if is_swap {
                least = least.min(before[column - 1] + 1);
            }
            now.push(least);
        }
        before = std::mem::replace(&mut last, now);
    }
    last[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_finds_its_name_and_another_word_finds_none() {
        let known = ["py-test", "py-types", "links", "secrets"];
        assert_eq!(near("py-tset", known), Some("py-test"));
        assert_eq!(near("link", known), Some("links"));
        assert_eq!(near("progam", ["program", "args"]), Some("program"));
        assert_eq!(near("deploy", known), None);
        assert_eq!(near("links", known), None, "it is the name itself");
        assert_eq!(near("", known), None);
    }
}
