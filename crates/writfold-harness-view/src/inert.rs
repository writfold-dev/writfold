//! What a terminal would act on, or draw as nothing, shown as text (#1315,
//! #1461). The text that is kept is never changed: the model, the journal
//! and a prompt brought back keep every byte, and only what is drawn goes
//! through here.
use std::borrow::Cow;

/// A terminal acts on `c`: a control character or a direction control.
pub fn acts(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// `c` draws as nothing: a zero-width character, a tag, a filler. A joiner
/// between two letters that are not ASCII is doing its work (an emoji of
/// several parts, a script that joins its letters) and is left.
fn nothing(before: Option<char>, c: char, after: Option<char>) -> bool {
    let joins = |side: Option<char>| side.is_some_and(|c| !c.is_ascii() && !acts(c));
    match c {
        '\u{200c}' | '\u{200d}' => !(joins(before) && joins(after)),
        '\u{00ad}'
        | '\u{034f}'
        | '\u{180e}'
        | '\u{200b}'
        | '\u{2028}'
        | '\u{2029}'
        | '\u{2060}'..='\u{2064}'
        | '\u{206a}'..='\u{206f}'
        | '\u{3164}'
        | '\u{feff}'
        | '\u{ffa0}'
        | '\u{fff9}'..='\u{fffb}'
        | '\u{1d173}'..='\u{1d17a}'
        | '\u{e0000}'..='\u{e007f}'
        | '\u{e0100}'..='\u{e01ef}'
        // Noncharacters: a row holds a tab as four of them (`tab`).
        | '\u{fdd0}'..='\u{fdef}' => true,
        _ => false,
    }
}

/// `c` is not drawn as itself where it stands between `before` and `after`.
/// A line break and a tab keep their meaning and are not of these.
pub fn unseen(before: Option<char>, c: char, after: Option<char>) -> bool {
    !matches!(c, '\n' | '\t') && (acts(c) || nothing(before, c, after))
}

/// How `c` is written where it is shown as text.
pub fn named(c: char) -> String {
    let point = u32::from(c);
    match c {
        '\n' => "\\n".to_owned(),
        '\t' => "\\t".to_owned(),
        '\r' => "\\r".to_owned(),
        c if c.is_control() => format!("\\x{point:02x}"),
        _ => format!("\\u{{{point:04x}}}"),
    }
}

/// Each character of `text`, with whether it is shown as text.
fn each(text: &str) -> impl Iterator<Item = (usize, char, bool)> + '_ {
    let mut before = None;
    let mut letters = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (at, c) = letters.next()?;
        let after = letters.peek().map(|&(_, next)| next);
        let unseen = unseen(before, c, after);
        before = Some(c);
        Some((at, c, unseen))
    })
}

/// How many characters of `text` are not drawn as themselves.
pub fn counted(text: &str) -> usize {
    each(text).filter(|&(_, _, unseen)| unseen).count()
}

/// A text as it may be drawn, and where its places are in that.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Shown {
    pub text: String,
    /// The bytes of `text` for each byte asked about, in the order asked.
    pub at: Vec<usize>,
    /// The ranges of `text` that name a character, for the warning tone.
    pub named: Vec<(usize, usize)>,
}

/// `text` with every character that is not drawn as itself named, and each
/// tab as `tab`. `places` are bytes of `text`; a line break stays one.
pub fn shown(text: &str, tab: &str, places: &[usize]) -> Shown {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&index| places.get(index).copied());
    let mut order = order.into_iter().peekable();
    let mut out = Shown {
        text: String::with_capacity(text.len()),
        at: vec![0; places.len()],
        named: Vec::new(),
    };
    let reach = |byte: usize, out: &mut Shown, order: &mut std::iter::Peekable<_>| {
        let due = |index: &usize| places.get(*index).is_some_and(|&place| place <= byte);
        while let Some(index) = order.next_if(due) {
            if let Some(slot) = out.at.get_mut(index) {
                *slot = out.text.len();
            }
        }
    };
    for (at, c, unseen) in each(text) {
        reach(at, &mut out, &mut order);
        match (c, unseen) {
            (_, true) => {
                let from = out.text.len();
                out.text.push_str(&named(c));
                out.named.push((from, out.text.len()));
            }
            ('\t', false) => out.text.push_str(tab),
            (c, false) => out.text.push(c),
        }
    }
    reach(usize::MAX, &mut out, &mut order);
    out
}

/// A painted row can hold nothing a terminal acts on, whatever made it:
/// what a source did not name is a replacement mark here.
pub fn net(row: &str) -> Cow<'_, str> {
    if row.contains(acts) {
        Cow::Owned(row.replace(acts, "\u{fffd}"))
    } else {
        Cow::Borrowed(row)
    }
}

#[cfg(test)]
mod tests;
