//! The `Names` type.

/// Which names the current scope has made. To enter a scope, to leave it and to ask cost one
/// step for each name that is made, whatever the nesting.
pub(super) struct Names {
    /// The scope that made each name last, by the number of the name. 0 for none.
    made_in: Vec<u32>,
    /// What `made_in` held before, for the scopes that are still open.
    undo: Vec<(u32, u32)>,
    current: u32,
    /// How many scopes there were.
    count: u32,
}

/// The scope around, to go back to.
pub(super) struct Outer {
    scope: u32,
    undo: usize,
}

impl Names {
    /// For a file with `count` names. It starts in the scope of the file.
    pub(super) fn new(count: usize) -> Self {
        Self {
            made_in: vec![0; count],
            undo: Vec::new(),
            current: 1,
            count: 1,
        }
    }

    pub(super) fn enter(&mut self) -> Outer {
        let outer = Outer {
            scope: self.current,
            undo: self.undo.len(),
        };
        self.count += 1;
        self.current = self.count;
        outer
    }

    pub(super) fn leave(&mut self, outer: &Outer) {
        while self.undo.len() > outer.undo {
            if let Some((name, scope)) = self.undo.pop() {
                self.made_in[name as usize] = scope;
            }
        }
        self.current = outer.scope;
    }

    /// Makes a name. True when the scope did not have it.
    pub(super) fn make(&mut self, name: u32) -> bool {
        let Some(made_in) = self.made_in.get_mut(name as usize) else {
            return true;
        };
        if *made_in == self.current {
            return false;
        }
        self.undo.push((name, *made_in));
        *made_in = self.current;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_hides_the_one_around_it_and_gives_it_back() {
        let mut names = Names::new(3);
        assert!(names.make(0));
        assert!(!names.make(0));
        let outer = names.enter();
        assert!(names.make(0));
        assert!(names.make(1));
        let inner = names.enter();
        assert!(names.make(1));
        names.leave(&inner);
        assert!(!names.make(1));
        names.leave(&outer);
        assert!(!names.make(0));
        assert!(names.make(1));
        assert!(names.make(9), "a number that is not there");
    }
}
