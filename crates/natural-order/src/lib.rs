//! Natural name order, shared by Strider and Westlight so the two list a
//! folder the same way: "file2" before "file10", case ignored, a leading dot
//! ignored. No dependencies, so Westlight can carry it when it stands alone.

use std::cmp::Ordering;

/// "file2" before "file10", case ignored, a leading dot ignored.
pub fn natural(a: &str, b: &str) -> Ordering {
    let key = |s: &str| s.trim_start_matches('.').to_lowercase();
    let (a, b) = (key(a), key(b));
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let ord = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::natural;

    #[test]
    fn numbers_compare_as_numbers_and_case_is_ignored() {
        let mut names = vec!["file10.jpg", "File2.jpg", "file1.jpg", ".hidden.png", "a.png", "file02b.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a.png", "file1.jpg", "File2.jpg", "file02b.jpg", "file10.jpg", ".hidden.png"]);
    }
}
