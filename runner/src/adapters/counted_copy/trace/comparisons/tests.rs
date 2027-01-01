use super::Test;

#[test]
fn distances_agree_with_every_nearby_integer_on_either_side() {
    for op in [
        b">".as_slice(),
        b">=",
        b"<",
        b"<=",
        b"==",
        b"!=",
        b"===",
        b"!==",
    ] {
        for reversed in [true, false] {
            for value in -3..=3 {
                let t = Test {
                    line: 1,
                    op,
                    value,
                    reversed,
                    returns: [1, 0],
                };
                for x in -4i32..=4 {
                    let taken = t.takes(x).unwrap();
                    let expected = (-6..=6)
                        .filter(|&y| t.takes(y).unwrap() != taken)
                        .map(|y| x.abs_diff(y))
                        .min();
                    assert_eq!(t.steps(x).unwrap(), expected);
                }
            }
        }
    }
}

#[test]
fn only_count_representable_integer_examples() {
    let high = Test {
        line: 1,
        op: b">",
        value: i32::MAX,
        reversed: false,
        returns: [1, 0],
    };
    assert_eq!(high.steps(i32::MIN).unwrap(), None);
    assert_eq!(high.cells(), 3);
    let low = Test {
        op: b"==",
        value: i32::MIN,
        ..high
    };
    assert_eq!(low.steps(i32::MAX).unwrap(), Some(u32::MAX));
    assert_eq!(low.cells(), 6);
}
