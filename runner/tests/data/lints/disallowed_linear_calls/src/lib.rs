//! Planted faults for the DES-17 linear call rows, one per path.

/// Inserts into a vector.
pub fn vec_insert(values: &mut Vec<u8>) {
    values.insert(0, 1);
}

/// Removes from a vector.
pub fn vec_remove(values: &mut Vec<u8>) {
    values.remove(0);
}

/// Inserts into a string.
pub fn string_insert(text: &mut String) {
    text.insert(0, 'a');
}

/// Inserts a string slice into a string.
pub fn string_insert_str(text: &mut String) {
    text.insert_str(0, "ab");
}
