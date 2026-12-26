//! Three-way text merge: the one implementation for external changes and sync.

/// Merges `ours` and `theirs` against their common `base`. `None` means a conflict.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> Option<String> {
    if ours == theirs {
        return Some(ours.to_owned());
    }
    if ours == base {
        return Some(theirs.to_owned());
    }
    if theirs == base {
        return Some(ours.to_owned());
    }
    diffy::merge(base, ours, theirs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trivial_cases() {
        assert_eq!(merge3("a", "a", "b").as_deref(), Some("b"));
        assert_eq!(merge3("a", "b", "a").as_deref(), Some("b"));
        assert_eq!(merge3("a", "c", "c").as_deref(), Some("c"));
    }

    #[test]
    fn disjoint_edits_merge() {
        let base = "one\ntwo\nthree\nfour\nfive\n";
        let ours = "ONE\ntwo\nthree\nfour\nfive\n";
        let theirs = "one\ntwo\nthree\nfour\nFIVE\n";
        assert_eq!(merge3(base, ours, theirs).as_deref(), Some("ONE\ntwo\nthree\nfour\nFIVE\n"));
    }

    #[test]
    fn overlapping_edits_conflict() {
        assert_eq!(merge3("a\n", "b\n", "c\n"), None);
    }
}
