//! The folders a call asks for, resolved by the host (#981): links are
//! followed, a sign-in is marked, and a run finds what was judged.
use super::*;
use crate::tools::run::folders::{as_judged, resolved, shown};
use writfold_runtime::testdir::Dir;

type Out = Result<(), String>;

fn home() -> Result<(Dir, PathBuf), String> {
    let at = Dir::new("folders-home").map_err(|e| e.to_string())?;
    for dir in [".ssh", ".config/gh", ".tool/keys", "lib/inner", "other"] {
        std::fs::create_dir_all(at.join(dir)).map_err(|e| e.to_string())?;
    }
    let real = std::fs::canonicalize(&at).map_err(|e| e.to_string())?;
    Ok((at, real))
}

fn link(from: &std::path::Path, to: &std::path::Path) -> Out {
    std::os::unix::fs::symlink(to, from).map_err(|e| e.to_string())
}

#[test]
fn a_folder_that_is_holds_or_links_to_a_sign_in_is_marked() -> Out {
    let (_guard, home) = home()?;
    link(&home.join("innocent"), &home.join(".ssh"))?;
    let roots = crate::roots::Roots {
        signin: vec![home.join(".tool/keys")],
        ..Default::default()
    };
    let signin = |name: &str| {
        let args = serde_json::json!({"read": [format!("~/{name}")]}).to_string();
        shown(&args, Some(&home), &roots)
            .iter()
            .map(|folder| folder.signin)
            .collect::<Vec<_>>()
    };
    for name in [
        ".ssh",
        "innocent",
        ".config",
        ".config/gh",
        ".tool",
        ".tool/keys",
    ] {
        assert_eq!(signin(name), [true], "{name}");
    }
    for name in ["lib", "lib/inner", "other"] {
        assert_eq!(signin(name), [false], "{name}");
    }
    let unread = crate::roots::Roots {
        problem: Some("unreadable".into()),
        ..Default::default()
    };
    let other = shown(r#"{"read":["~/other"]}"#, Some(&home), &unread);
    assert!(other.iter().all(|folder| folder.signin), "{other:?}");
    let gone = shown(r#"{"read":["~/lib","~/none"]}"#, Some(&home), &roots);
    assert!(
        gone.is_empty(),
        "one unresolved folder offers none: {gone:?}"
    );
    Ok(())
}

#[test]
fn a_link_swapped_in_after_the_judgment_stops_the_run() -> Out {
    let (_guard, home) = home()?;
    let args = r#"{"read":["~/lib/inner"],"why":"x"}"#;
    let mut asked = call("ls", serde_json::json!({}));
    asked.args = args.into();
    asked.shows = shown(args, Some(&home), &Default::default());
    assert_eq!(asked.shows.len(), 1);
    let now = || {
        let want = crate::tools::run::args::parse(args)?;
        resolved(&want, Some(&home)).and_then(|more| as_judged(&asked, &more))
    };
    now()?;
    std::fs::remove_dir(home.join("lib/inner")).map_err(|e| e.to_string())?;
    link(&home.join("lib/inner"), &home.join(".ssh"))?;
    let why = now().err().ok_or("the swapped link was followed")?;
    assert!(why.contains("does not lead where it did"), "{why}");
    Ok(())
}
