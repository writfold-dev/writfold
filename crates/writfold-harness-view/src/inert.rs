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

/// Which characters a text is drawn with as names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rule {
    /// A command, why it is asked, a name, a path: what is read is what
    /// runs, so everything that draws as nothing is named.
    Whole,
    /// A prompt: as [`Rule::Whole`], but a joiner at work is left.
    Prompt,
    /// An agent's reply, a web page, a program's or a file's output:
    /// controls and direction marks are named; what is harmlessly invisible
    /// (a soft hyphen, a BOM, variation selectors, joiners and the rest) is
    /// left to the terminal.
    Passing,
}

fn joiner(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}')
}

/// `c` draws as nothing. It is every code point Unicode says may be left
/// undrawn (`Default_Ignorable_Code_Point`) but the variation selectors,
/// which pick the form of the sign before them (U+FE0F makes an emoji of
/// it; U+180B to U+180D and U+180F do the same for a Mongolian letter), and
/// besides those the line and paragraph separators and the marks of an
/// interlinear note, which a terminal draws as nothing too.
fn nothing(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200d}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// A joiner at work: exactly one, between two signs that are neither a
/// joiner, a named character, a space nor punctuation (an emoji of several
/// parts, a script that joins its letters).
fn at_work(before: Option<char>, after: Option<char>) -> bool {
    let sign = |side: Option<char>| {
        side.is_some_and(|c| {
            !(c.is_ascii()
                || c.is_whitespace()
                || joiner(c)
                || acts(c)
                || nothing(c)
                || punctuation(c))
        })
    };
    sign(before) && sign(after)
}

/// The punctuation beside ASCII's: Latin-1's, the general block, CJK's and
/// its full-width forms, Arabic's and the Indic stops.
fn punctuation(c: char) -> bool {
    matches!(
        c,
        '\u{a1}'..='\u{bf}'
            | '\u{60c}'
            | '\u{61b}'
            | '\u{61f}'
            | '\u{66a}'..='\u{66d}'
            | '\u{6d4}'
            | '\u{964}'
            | '\u{965}'
            | '\u{2010}'..='\u{205e}'
            | '\u{3000}'..='\u{303f}'
            | '\u{ff01}'..='\u{ff0f}'
            | '\u{ff1a}'..='\u{ff20}'
            | '\u{ff3b}'..='\u{ff40}'
            | '\u{ff5b}'..='\u{ff65}'
    )
}

/// `c` is not drawn as itself by `rule` where it stands between `before`
/// and `after`. A line break and a tab keep their meaning and are not of
/// these.
pub fn unseen(rule: Rule, before: Option<char>, c: char, after: Option<char>) -> bool {
    if matches!(c, '\n' | '\t') {
        return false;
    }
    // A row holds a tab as four noncharacters (`tab`): one of the text's
    // own is never taken for them.
    if acts(c) || matches!(c, '\u{fdd0}'..='\u{fdef}') {
        return true;
    }
    match rule {
        Rule::Passing => false,
        Rule::Whole => nothing(c),
        Rule::Prompt => nothing(c) && !(joiner(c) && at_work(before, after)),
    }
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
fn each(rule: Rule, text: &str) -> impl Iterator<Item = (usize, char, bool)> + '_ {
    let mut before = None;
    let mut letters = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (at, c) = letters.next()?;
        let after = letters.peek().map(|&(_, next)| next);
        let unseen = unseen(rule, before, c, after);
        before = Some(c);
        Some((at, c, unseen))
    })
}

/// `text` on one row of a command: what `rule` does not draw as itself,
/// and every line break and tab, written out.
pub fn written(rule: Rule, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (_, c, unseen) in each(rule, text) {
        match unseen || matches!(c, '\n' | '\t') {
            true => out.push_str(&named(c)),
            false => out.push(c),
        }
    }
    out
}

/// The characters of a prompt that are not drawn as themselves: those a
/// terminal acts on, and those that draw as nothing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Unseen {
    pub control: usize,
    pub invisible: usize,
}

impl Unseen {
    pub fn any(self) -> bool {
        self.control > 0 || self.invisible > 0
    }
}

pub fn counted(text: &str) -> Unseen {
    let mut counted = Unseen::default();
    for (_, c, unseen) in each(Rule::Prompt, text) {
        if unseen {
            match acts(c) {
                true => counted.control = counted.control.saturating_add(1),
                false => counted.invisible = counted.invisible.saturating_add(1),
            }
        }
    }
    counted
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

/// A prompt as it may be drawn: every character that is not drawn as itself
/// named (by [`Rule::Prompt`]), and each tab as `tab`. `places` are bytes of `text`; a line break stays one.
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
    for (at, c, unseen) in each(Rule::Prompt, text) {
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
