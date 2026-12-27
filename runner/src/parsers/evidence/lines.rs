//! The `Lines` type of the `evidence` module, in its own file (CODE-13).

/// The lines of an output, and which of them a reader has taken.
pub(super) struct Lines<'a> {
    all: Vec<&'a str>,
    is_used: Vec<bool>,
}

impl<'a> Lines<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        let all: Vec<&str> = text.lines().collect();
        Self {
            is_used: vec![false; all.len()],
            all,
        }
    }

    /// The lines that nobody has taken, each with its place.
    pub(super) fn free(&self) -> Vec<(usize, &'a str)> {
        let all = self.all.iter().copied().enumerate();
        all.filter(|(at, _)| !self.is_used[*at]).collect()
    }

    /// Takes the line at `at`.
    pub(super) fn take(&mut self, at: usize) {
        if let Some(is_used) = self.is_used.get_mut(at) {
            *is_used = true;
        }
    }

    /// The taken lines.
    pub(super) fn used(&self) -> Vec<String> {
        let all = self.all.iter().zip(&self.is_used);
        let used = all.filter(|(line, is_used)| **is_used && !line.trim().is_empty());
        used.map(|(line, _)| (*line).to_owned()).collect()
    }
}
