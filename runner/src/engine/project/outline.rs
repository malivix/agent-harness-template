//! Which token belongs to which function.

use super::super::facts::{FunctionMark, TokenSpan};

/// The functions of a file with a name, by place. A token belongs to the innermost one around it,
/// so each token has one owner, and a pass over the own tokens of all functions is linear.
#[derive(Debug)]
pub(in crate::engine) struct Outline {
    /// Sorted by the first token, an outer one before its inner ones.
    places: Vec<Place>,
    /// The number of tokens, without the last one.
    tokens: u32,
}

/// One function in an [`Outline`].
#[derive(Clone, Copy, Debug)]
pub(in crate::engine) struct Place {
    /// Its tokens. They lie inside those of the function around it.
    pub(in crate::engine) span: TokenSpan,
    /// Its row in `Tree::functions`.
    pub(in crate::engine) row: u32,
    /// The position of the function around it.
    parent: Option<u32>,
    /// The position of the first function that is not inside it.
    next: u32,
}

impl Outline {
    /// The outline of `functions` in a file of so many tokens, without the last one.
    ///
    /// The spans should be nested. One that sticks out is cut, so a fault of a tree reader cannot
    /// give a token two owners.
    pub(in crate::engine) fn new(functions: &[FunctionMark], tokens: u32) -> Self {
        let mut places: Vec<Place> = (0..)
            .zip(functions)
            .filter(|(_, mark)| mark.span.first < tokens && mark.span.last >= mark.span.first)
            .map(|(row, mark)| Place {
                span: mark.span,
                row,
                parent: None,
                next: 0,
            })
            .collect();
        // Readers write them in this order, and then it costs one pass.
        places.sort_by_key(|place| (place.span.first, u32::MAX - place.span.last));
        let mut open: Vec<u32> = Vec::new();
        for index in 0..count(places.len()) {
            let first = places[index as usize].span.first;
            while let Some(&around) = open.last()
                && places[around as usize].span.last < first
            {
                places[around as usize].next = index;
                open.pop();
            }
            let parent = open.last().copied();
            let limit = parent.map_or(tokens - 1, |around| places[around as usize].span.last);
            let own = &mut places[index as usize];
            own.parent = parent;
            own.span.last = own.span.last.min(limit);
            open.push(index);
        }
        let end = count(places.len());
        for around in open {
            places[around as usize].next = end;
        }
        Self { places, tokens }
    }

    /// All functions, an outer one before its inner ones.
    pub(in crate::engine) fn places(&self) -> &[Place] {
        &self.places
    }

    /// The parts of the function at `position` that belong to no inner one, or of the top of the
    /// file. Behind each part but the last stands an inner function.
    pub(in crate::engine) fn own(&self, position: Option<u32>) -> Own<'_> {
        let place = position.and_then(|position| self.places.get(position as usize));
        let (start, end, child, stop) = match (position, place) {
            (Some(position), Some(place)) => (
                place.span.first,
                place.span.last + 1,
                position + 1,
                place.next,
            ),
            _ => (0, self.tokens, 0, count(self.places.len())),
        };
        Own {
            places: &self.places,
            start,
            end,
            child,
            stop,
            is_done: false,
        }
    }

    /// The position of the innermost function around `token`.
    pub(in crate::engine) fn around(&self, token: u32) -> Option<u32> {
        let after = self
            .places
            .partition_point(|place| place.span.first <= token);
        let mut found = after.checked_sub(1).map(count);
        while let Some(position) = found {
            let place = self.places[position as usize];
            if place.span.last >= token {
                break;
            }
            found = place.parent;
        }
        found
    }

    /// Answers [`Outline::around`] for tokens that mostly rise, without a search for each.
    pub(in crate::engine) fn finder(&self) -> Finder<'_> {
        Finder {
            outline: self,
            first: 1,
            last: 0,
            found: None,
        }
    }
}

/// See [`Outline::own`]. It gives each part with the inner function behind it.
#[derive(Debug)]
pub(in crate::engine) struct Own<'a> {
    places: &'a [Place],
    start: u32,
    end: u32,
    child: u32,
    stop: u32,
    is_done: bool,
}

impl Iterator for Own<'_> {
    /// The first token, the one after the last, and the position of the inner function there.
    type Item = (u32, u32, Option<u32>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.is_done {
            return None;
        }
        let start = self.start;
        if self.child >= self.stop {
            self.is_done = true;
            return Some((start, self.end, None));
        }
        let position = self.child;
        let inner = self.places[position as usize];
        self.child = inner.next;
        self.start = inner.span.last + 1;
        Some((start, inner.span.first.max(start), Some(position)))
    }
}

/// See [`Outline::finder`].
#[derive(Debug)]
pub(in crate::engine) struct Finder<'a> {
    outline: &'a Outline,
    first: u32,
    last: u32,
    found: Option<u32>,
}

impl Finder<'_> {
    /// The row of the innermost function around `token`.
    pub(in crate::engine) fn row(&mut self, token: u32) -> Option<u32> {
        let places = &self.outline.places;
        if token < self.first || token > self.last {
            let next = places.partition_point(|place| place.span.first <= token);
            self.found = self.outline.around(token);
            let end = self.found.map_or(self.outline.tokens, |position| {
                places[position as usize].span.last
            });
            let inner = places.get(next).map(|place| place.span.first - 1);
            (self.first, self.last) = (token, inner.map_or(end, |inner| inner.min(end)));
        }
        Some(places[self.found? as usize].row)
    }

    /// The same for a node that has the token of its first part, such as a ternary. When that part
    /// is a function, the node stands around it.
    pub(in crate::engine) fn row_around(&mut self, token: u32) -> Option<u32> {
        self.row(token)?;
        let places = &self.outline.places;
        let own = places[self.found? as usize];
        if own.span.first != token {
            return Some(own.row);
        }
        Some(places[own.parent? as usize].row)
    }
}

fn count(length: usize) -> u32 {
    // A file has at most 2 million tokens.
    u32::try_from(length).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::super::super::facts::{FunctionFlags, NodeIndex, Rows};
    use super::*;
    use crate::fixture::Random;

    fn mark(first: u32, last: u32) -> FunctionMark {
        FunctionMark {
            node: NodeIndex(0),
            name: first,
            span: TokenSpan { first, last },
            owner: None,
            item: 0,
            parameters: Rows::default(),
            result: None,
            flags: FunctionFlags::default(),
        }
    }

    /// Looks at every function for every token.
    fn slow(functions: &[FunctionMark], token: u32) -> Option<u32> {
        let around = (0..).zip(functions).filter(|(_, mark)| {
            let span = mark.span;
            (span.first..=span.last).contains(&token)
        });
        around
            .min_by_key(|(_, mark)| mark.span.last - mark.span.first)
            .map(|(row, _)| row)
    }

    #[test]
    fn each_token_has_the_innermost_function() {
        let functions = [
            mark(2, 20),
            mark(4, 8),
            mark(5, 6),
            mark(10, 12),
            mark(30, 31),
        ];
        let outline = Outline::new(&functions, 40);
        let mut finder = outline.finder();
        for token in 0..40 {
            let row = outline.around(token);
            let row = row.map(|position| outline.places()[position as usize].row);
            assert_eq!(row, slow(&functions, token), "{token}");
            assert_eq!(finder.row(token), row, "{token}");
        }
        for token in (0..40).rev() {
            assert_eq!(finder.row(token), slow(&functions, token), "{token}");
        }
    }

    #[test]
    fn a_node_that_starts_with_a_function_stands_around_it() {
        // `(function f() {})() ? a : b` in a function, and another one in none.
        let outline = Outline::new(&[mark(2, 20), mark(4, 8), mark(30, 31)], 40);
        let mut finder = outline.finder();
        let rows = [4, 5, 9, 30, 35].map(|token| finder.row_around(token));
        assert_eq!(rows, [Some(0), Some(1), Some(0), None, None]);
    }

    #[test]
    fn own_parts_cover_each_token_once_whatever_the_spans_are() {
        let mut random = Random::new(11);
        for _ in 0..2_000 {
            let functions: Vec<FunctionMark> = (0..random.below(8))
                .map(|_| mark(random.below(30), random.below(40)))
                .collect();
            let outline = Outline::new(&functions, 25);
            let mut owners = [0; 25];
            let positions = (0..count(outline.places().len())).map(Some);
            for position in positions.chain([None]) {
                for token in outline.own(position).flat_map(|(start, end, _)| start..end) {
                    owners[token as usize] += 1;
                    assert_eq!(outline.around(token), position);
                }
            }
            assert_eq!(owners, [1; 25], "{functions:?}");
        }
    }
}
