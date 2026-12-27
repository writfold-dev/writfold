//! The key of a repository's URL (#1673).
use writfold_records::repo_url::{key, same};

/// One answer for each row of the issue's table, and a few beside it.
#[test]
fn each_form_has_one_key() {
    for (url, want) in [
        (
            "https://github.com/Org/Repo.git",
            Some("github.com/org/repo"),
        ),
        ("git@github.com:Org/Repo.git", Some("github.com/org/repo")),
        (
            "ssh://git@GitHub.com:22/org/repo/",
            Some("github.com/org/repo"),
        ),
        (
            "https://user@github.com:443/org/repo",
            Some("github.com/org/repo"),
        ),
        ("github.com/Org/Repo", Some("github.com/org/repo")),
        (
            "ssh://git@example.org:2222/org/repo.git",
            Some("example.org:2222/org/repo"),
        ),
        (
            "example.org:2222/org/repo",
            Some("example.org:2222/org/repo"),
        ),
        ("host:/srv/repo.git", Some("host/srv/repo")),
        ("ssh://[::1]:2222/a", Some("[::1]:2222/a")),
        ("ssh://[::1]/a", Some("[::1]/a")),
        ("/srv/git/Repo.git", Some("/srv/git/Repo")),
        ("file:///srv/git/Repo.git", Some("/srv/git/Repo")),
        ("file://localhost/srv/git/Repo", Some("/srv/git/Repo")),
        ("../Other.git/", Some("../Other")),
        ("https://example.org/", None),
        ("", None),
    ] {
        assert_eq!(key(url).as_deref(), want, "{url}");
    }
    assert!(!same("/srv/git/Repo", "/srv/git/repo"));
    assert!(!same("ssh://host.example:1/a", "ssh://host.example:2/a"));
    assert!(!same("https://example.org/", "https://example.org/"));
}

/// Over every host and path of a small set: the short, `ssh://` and
/// `https://` forms of one repository have one key, and the key of a key is
/// itself.
#[test]
fn the_forms_of_one_repository_share_a_key_and_a_key_keeps_it() {
    let hosts = ["example.org", "Git.Example.ORG", "a.b"];
    let paths = ["r", "Org/Repo", "a/b/c.d", "Up/x.git", "w.GIT", "y/"];
    for host in hosts {
        for path in paths {
            let forms = [
                format!("git@{host}:{path}"),
                format!("ssh://git@{host}/{path}"),
                format!("https://{host}/{path}"),
                format!("https://{}/{}", host.to_uppercase(), path.to_uppercase()),
            ];
            let first = key(&forms[0]);
            assert!(first.is_some(), "{forms:?}");
            for form in &forms {
                assert_eq!(key(form), first, "{form}");
            }
            let ported = key(&format!("ssh://{host}:2222/{path}"));
            assert_ne!(ported, first);
            for made in [first, ported, key(&format!("/srv/{path}"))] {
                assert_eq!(made.as_deref().and_then(key), made);
            }
        }
    }
}
