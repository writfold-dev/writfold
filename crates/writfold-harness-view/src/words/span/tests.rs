use super::*;

fn words(text: &str) -> Vec<&str> {
    let found = spans(text.as_bytes(), &[]);
    found.iter().map(|span| &text[span.at..span.end]).collect()
}

#[test]
fn a_word_begins_where_one_can_and_ends_at_what_it_may_not_hold() {
    assert_eq!(
        words("/a and @b/c.rs, (/d) \"@e"),
        ["/a", "@b/c.rs,", "/d", "@e"]
    );
    assert_eq!(words("a/b ops@x.org 1/2 https://x"), Vec::<&str>::new());
    assert_eq!(words("/a/b /é,x // @a(@b"), ["/a", "/é", "/", "@a(", "@b"]);
    assert_eq!(words("\u{a0}/a\u{3000}@b\u{2003}/"), ["/a", "@b", "/"]);
}

#[test]
fn nothing_in_a_fold_is_a_word_and_one_may_stand_beside_it() {
    let text = "/ab/c /d/e@f";
    let found = spans(text.as_bytes(), &[(3, 9)]);
    let at: Vec<_> = found.iter().map(|span| span.range()).collect();
    assert_eq!(at, [(0, 3)]);
    let at: Vec<_> = spans(text.as_bytes(), &[(3, 10)])
        .iter()
        .map(|s| s.range())
        .collect();
    assert_eq!(at, [(0, 3), (10, 12)]);
}

#[test]
fn a_blank_is_what_the_language_calls_one() {
    for c in '\0'..=char::MAX {
        let text = c.to_string();
        let wide = if c.is_whitespace() { c.len_utf8() } else { 0 };
        assert_eq!(blank(text.as_bytes(), 0), wide, "{c:?}");
    }
}
