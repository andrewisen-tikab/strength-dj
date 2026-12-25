//! Forgiving search. The Player has the same in `player/src/search.ts`, checked by
//! `shared/search.json`.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Without accents, in lower case.
fn plain(text: &str) -> String {
    text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// What was typed, word by word. Signs only count as nothing: AC/DC is acdc.
fn typed(query: &str) -> Vec<Vec<char>> {
    plain(query)
        .split_whitespace()
        .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect())
        .filter(|word: &Vec<char>| !word.is_empty())
        .collect()
}

/// How many mistakes a word may have. Short ones would soon be like anything.
fn allowed(length: usize) -> usize {
    match length {
        0..4 => 0,
        4..8 => 1,
        _ => 2,
    }
}

/// The fewest letters to add, drop, change or swap with the next one to make `word` into the start
/// of `text`. It is only the start because the rest may not have been typed yet.
fn mistakes(word: &[char], text: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=text.len()).collect();
    for (i, letter) in word.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, other) in text.iter().enumerate() {
            let mut least =
                (last[j] + usize::from(letter != other)).min(last[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && *letter == text[j - 1] && word[i - 1] == *other {
                least = least.min(before[j - 1] + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut last, row);
    }
    last.into_iter().min().unwrap_or(0)
}

/// How many mistakes there are in what was typed, or none at all if it is something else.
fn distance(words: &[Vec<char>], text: &str) -> Option<usize> {
    let text = plain(text);
    let parts: Vec<&str> =
        text.split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).collect();
    // From the start of each word and on into the next ones, which may have been typed as one.
    let starts: Vec<Vec<char>> =
        (0..parts.len()).map(|i| parts[i..].concat().chars().collect()).collect();
    let mut sum = 0;
    for word in words {
        let whole: String = word.iter().collect();
        if parts.iter().any(|part| part.contains(&whole)) {
            continue;
        }
        let most = allowed(word.len());
        let fewest = starts
            .iter()
            .map(|start| mistakes(word, &start[..start.len().min(word.len() + most)]))
            .min()
            .filter(|n| *n <= most)?;
        sum += fewest;
    }
    Some(sum)
}

/// The items whose text is closest to what was typed. Those with a mistake only if none is right.
pub fn search<T>(items: Vec<T>, text: impl Fn(&T) -> String, query: &str) -> Vec<T> {
    let words = typed(query);
    let found: Vec<(T, usize)> = items
        .into_iter()
        .filter_map(|item| distance(&words, &text(&item)).map(|far| (item, far)))
        .collect();
    let closest = found.iter().map(|(_, far)| *far).min();
    found.into_iter().filter(|(_, far)| Some(*far) == closest).map(|(item, _)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Shared {
        tracks: Vec<String>,
        searches: Vec<Case>,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        query: String,
        finds: Vec<usize>,
    }

    #[test]
    fn finds_the_same_as_the_player() {
        let shared: Shared =
            serde_json::from_str(include_str!("../../shared/search.json")).unwrap();
        for case in shared.searches {
            let all = (0..shared.tracks.len()).collect();
            let found = search(all, |i| shared.tracks[*i].clone(), &case.query);
            assert_eq!(found, case.finds, "{}: {}", case.name, case.query);
        }
    }
}
