//! Exact unrestricted Damerau-Levenshtein for bounded ASCII names.
// The extra row and column stand for a letter never previously seen.
pub(super) fn edits(a: &[u8], b: &[u8]) -> usize {
    let sentinel = a.len() + b.len();
    let width = b.len() + 2;
    let mut table = vec![sentinel; (a.len() + 2) * width];
    let mut seen = [0; 256];
    for j in 0..=b.len() {
        table[width + j + 1] = j;
    }
    for (i, &left) in a.iter().enumerate() {
        let row = (i + 2) * width;
        table[row + 1] = i + 1;
        let mut last = 0;
        for (j, &right) in b.iter().enumerate() {
            let earlier = seen[usize::from(right)];
            let swap = table[earlier * width + last] + (i - earlier) + (j - last) + 1;
            let position = row + j + 2;
            let replace = table[position - width - 1] + usize::from(left != right);
            let one = table[position - width].min(table[position - 1]) + 1;
            table[position] = one.min(replace).min(swap);
            if left == right {
                last = j + 1;
            }
        }
        seen[usize::from(left)] = i + 1;
    }
    table[table.len() - 1]
}
