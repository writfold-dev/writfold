use super::*;
use alloc::vec;

fn known() -> Vec<Vec<u8>> {
    vec![b"openai".to_vec(), b"kimi".to_vec()]
}

fn named(provider: usize, id: &[u8]) -> Named {
    Named {
        provider,
        id: id.to_vec(),
    }
}

#[test]
fn a_credential_goes_to_its_own_origins_only() {
    assert_eq!(attach(&[1, 2], 2), Wear::Attach);
    assert_eq!(attach(&[1, 2], 3), Wear::Bare);
    assert_eq!(attach(&[], 0), Wear::Bare);
}

#[test]
fn another_provider_is_asked_about_or_refused() {
    assert_eq!(goes(1, 1, &[], false), Goes::Send);
    assert_eq!(goes(2, 1, &[2], false), Goes::Send);
    assert_eq!(goes(2, 1, &[3], true), Goes::Ask);
    assert_eq!(goes(2, 1, &[], false), Goes::Refuse);
}

#[test]
fn a_name_is_read_as_it_was_written() {
    let known = known();
    assert_eq!(split(b"kimi/k3", &known, 0), named(1, b"k3"));
    assert_eq!(split(b"openai/a/b", &known, 1), named(0, b"a/b"));
    assert_eq!(split(b"k3", &known, 1), named(1, b"k3"));
    assert_eq!(split(b"kimmi/k3", &known, 1), named(1, b"kimmi/k3"));
    assert_eq!(split(b"kim/k3", &known, 0), named(0, b"kim/k3"));
    assert_eq!(split(b"kimi", &known, 0), named(0, b"kimi"));
    assert_eq!(split(b"kimi/", &known, 0), named(1, b""));
    assert_eq!(show(b"kimi", b"k3"), b"kimi/k3".to_vec());
}

#[test]
fn a_narrow_column_keeps_the_prefix_where_it_tells() {
    let known = known();
    assert_eq!(short(b"kimi", b"k3", &known, true), b"k3".to_vec());
    assert_eq!(short(b"kimi", b"k3", &known, false), b"kimi/k3".to_vec());
    assert_eq!(
        short(b"kimi", b"meta/llama", &known, true),
        b"meta/llama".to_vec()
    );
    assert_eq!(
        short(b"kimi", b"openai/oss", &known, true),
        b"kimi/openai/oss".to_vec()
    );
}
