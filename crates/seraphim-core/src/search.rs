//! Matching typed words against action names, for the Ctrl+K action search.

/// How well `query` matches `label`, lower is better; `None` when a word isn't found.
///
/// Case is ignored. Each word is found where a word of the label starts (best), in the
/// label's initials ("bo" for Black Out), or anywhere inside it. An empty query matches
/// everything equally.
pub fn score(query: &str, label: &str) -> Option<u32> {
    let label = label.to_lowercase();
    let initials: String = words(&label).filter_map(|w| w.chars().next()).collect();
    let mut total = 0;
    for word in query.to_lowercase().split_whitespace() {
        total += if let Some(i) = words(&label).position(|w| w.starts_with(word)) {
            // Earlier words first: "out" ranks "Black Out 2" above "Bring Windows Out".
            i as u32
        } else if word.chars().count() > 1 && initials.contains(word) {
            20
        } else if label.contains(word) {
            40
        } else {
            return None;
        };
    }
    Some(total)
}

/// The label's words: letters and digits in a row.
fn words(label: &str) -> impl Iterator<Item = &str> {
    label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// The labels' indices that match `query`, best first (ties keep their order).
pub fn rank<'a>(query: &str, labels: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut found: Vec<(u32, usize)> = labels
        .into_iter()
        .enumerate()
        .filter_map(|(i, l)| score(query, l).map(|s| (s, i)))
        .collect();
    found.sort_by_key(|&(s, i)| (s, i));
    found.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_match_starts_initials_then_insides() {
        assert_eq!(score("", "Identify"), Some(0));
        assert_eq!(score("ident", "Identify"), Some(0));
        assert_eq!(score("IDENT", "identify"), Some(0), "case is ignored");
        assert_eq!(score("out 2", "Black Out 2 WIDE 34"), Some(1 + 2));
        assert_eq!(score("bo", "Black Out 2 WIDE 34"), Some(20), "initials");
        assert_eq!(score("tify", "Identify"), Some(40), "inside a word");
        assert_eq!(score("grid 3", "Grid on 2 WIDE 34"), Some(4), "3 starts 34");
        assert_eq!(
            score("ide 4", "Grid on 2 WIDE 34"),
            Some(80),
            "both inside words"
        );
        assert_eq!(score("grid 5", "Grid on 2 WIDE 34"), None);
        assert_eq!(score("x", "Black Out"), None, "one letter isn't initials");
    }

    #[test]
    fn rank_puts_the_best_first_and_drops_the_rest() {
        let labels = [
            "Bring Windows Here",
            "Black Out 2 WIDE 34",
            "Settings: Show",
        ];
        assert_eq!(rank("black", labels), vec![1]);
        assert_eq!(rank("", labels), vec![0, 1, 2]);
        assert_eq!(rank("sh", labels), vec![2]);
        // "wi" starts "Windows" (word 1) and "WIDE" (word 3): Windows first.
        assert_eq!(rank("wi", labels), vec![0, 1]);
    }
}
