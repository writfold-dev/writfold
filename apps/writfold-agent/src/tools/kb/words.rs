//! The words of one verb line.

/// The words of one verb line: split at blanks, except inside single or
/// double quotes, which are removed. No escapes and no expansion.
pub fn words(line: &str) -> Result<Vec<String>, String> {
    let (mut out, mut word, mut open, mut quote) = (Vec::new(), String::new(), false, None);
    for ch in line.chars() {
        match quote {
            Some(mark) if ch == mark => quote = None,
            Some(_) => word.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                open = true;
            }
            None if ch.is_whitespace() => {
                if open {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            None => {
                word.push(ch);
                open = true;
            }
        }
    }
    if quote.is_some() {
        return Err("kb: a quote is left open; close it and send the line again".into());
    }
    if open {
        out.push(word);
    }
    Ok(out)
}
