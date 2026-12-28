//! The Markdown of the messages, for the places that show it as plain text.

/// `text` with the name of each link where the link was.
pub fn without_links(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        plain.push_str(&rest[..start]);
        let link = &rest[start..];
        match read_link(link) {
            Some((name, length)) => {
                plain.push_str(name);
                rest = &link[length..];
            }
            None => {
                plain.push('[');
                rest = &link[1..];
            }
        }
    }
    plain.push_str(rest);
    plain
}

/// The first words of `text`, without the marks of its format.
pub fn beginning(text: &str, max_chars: usize) -> String {
    let plain: String = without_links(text)
        .chars()
        .filter(|character| !matches!(character, '*' | '`' | '#' | '|'))
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    match plain.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", plain[..end].trim_end()),
        None => plain,
    }
}

/// The name of the link that `text` starts with, and how long the whole link is.
fn read_link(text: &str) -> Option<(&str, usize)> {
    let name_end = text.find("](")?;
    let name = &text[1..name_end];
    if name.is_empty() || name.contains(['[', '\n']) {
        return None;
    }
    let address = &text[name_end + 2..];
    // Between `<` and `>` it can have spaces and parentheses.
    let length = match address.strip_prefix('<') {
        Some(address) => address.find(">)")? + 3,
        None => address.find(')')? + 1,
    };
    if address[..length].contains('\n') {
        return None;
    }
    Some((name, name_end + 2 + length))
}
