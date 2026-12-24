//! The folders a call asks for, resolved by the host (#981): links are
//! followed, a sign-in is marked, and a run finds what was judged.
use super::*;
use crate::roots::signin::SIGNIN;
use crate::tools::run::folders::{as_judged, resolved, shown};
use writfold_runtime::testdir::Dir;

type Out = Result<(), String>;

/// The folders a call with these arguments carries: resolved when it arrived.
pub(super) fn judged(args: &str) -> Vec<writfold_harness::event::Shown> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    shown(
        args,
        (std::path::Path::new("/nonexistent"), home.as_deref()),
        &Default::default(),
    )
}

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
        shown(
            &args,
            (std::path::Path::new("/nonexistent"), Some(&home)),
            &roots,
        )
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
    let other = shown(
        r#"{"read":["~/other"]}"#,
        (std::path::Path::new("/nonexistent"), Some(&home)),
        &unread,
    );
    assert!(other.iter().all(|folder| folder.signin), "{other:?}");
    let gone = shown(
        r#"{"read":["~/lib","~/none"]}"#,
        (std::path::Path::new("/nonexistent"), Some(&home)),
        &roots,
    );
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
    asked.shows = shown(
        args,
        (std::path::Path::new("/nonexistent"), Some(&home)),
        &Default::default(),
    );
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

/// The box named no real path for a folder that could not be resolved, so it
/// is not run even when the name leads somewhere by then.
#[test]
fn a_folder_that_dangled_when_judged_is_refused_at_the_run() -> Out {
    let (_guard, home) = home()?;
    link(&home.join("later"), &home.join("not-yet"))?;
    let args = r#"{"read":["~/later"],"why":"x"}"#;
    let mut asked = call("ls", serde_json::json!({}));
    asked.args = args.into();
    asked.shows = shown(
        args,
        (std::path::Path::new("/nonexistent"), Some(&home)),
        &Default::default(),
    );
    assert!(asked.shows.is_empty(), "{:?}", asked.shows);
    std::fs::create_dir(home.join("not-yet")).map_err(|e| e.to_string())?;
    let want = crate::tools::run::args::parse(args)?;
    let more = resolved(&want, Some(&home))?;
    let why = as_judged(&asked, &more).err().ok_or("it was bound")?;
    assert!(why.contains("does not lead where it did"), "{why}");
    Ok(())
}

#[test]
fn the_guide_lists_the_places_the_host_holds() -> Out {
    let guide = include_str!("../../../../../../docs/guide/harness.md");
    let from = guide.split_once("lies under or holds").ok_or("no list")?.1;
    let list = from.split_once("One under").ok_or("no end of the list")?.0;
    let listed: Vec<&str> = (list.split('`'))
        .filter_map(|word| word.strip_prefix("~/"))
        .collect();
    assert_eq!(listed, SIGNIN);
    Ok(())
}
