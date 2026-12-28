//! Finds words in what was said in the chats, without minding capitals or accents.

use crate::markdown;

/// How much is shown around what was found, in characters.
const BEFORE: usize = 36;
const AFTER: usize = 120;

/// One character for each one of the text, so the positions are the same.
fn plain(character: char) -> char {
    let lower = character.to_lowercase().next().unwrap_or(character);
    match lower {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// The words of a search.
pub fn words(search: &str) -> Vec<Vec<char>> {
    search
        .split_whitespace()
        .map(|word| word.chars().map(plain).collect())
        .collect()
}

/// The part of `text` around the first word, if it has all of them.
pub fn excerpt(text: &str, words: &[Vec<char>]) -> Option<String> {
    let characters: Vec<char> = markdown::without_links(text).chars().collect();
    let folded: Vec<char> = characters.iter().copied().map(plain).collect();
    let position = |word: &Vec<char>| folded.windows(word.len()).position(|part| part == word);
    let first = position(words.first()?)?;
    if !words.iter().skip(1).all(|word| position(word).is_some()) {
        return None;
    }
    let from = first.saturating_sub(BEFORE);
    let to = (first + AFTER).min(characters.len());
    // Marks of the format, which nobody reads.
    let part: String = characters
        .get(from..to)?
        .iter()
        .filter(|character| !matches!(character, '*' | '`' | '#' | '|'))
        .collect();
    let part = part.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = if from > 0 { "…" } else { "" };
    let end = if to < characters.len() { "…" } else { "" };
    Some(format!("{start}{part}{end}"))
}
