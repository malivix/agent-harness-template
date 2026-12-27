//! What a fact of an adapter becomes.

use super::whole_number;

#[test]
fn only_a_whole_number_is_a_count() {
    assert_eq!(whole_number(0.0), Some(0));
    assert_eq!(whole_number(-0.0), Some(0));
    assert_eq!(whole_number(12_345_678.0), Some(12_345_678));
    for wrong in [-1.0, 0.5, 1e16, f64::NAN, f64::INFINITY] {
        assert_eq!(whole_number(wrong), None);
    }
}
