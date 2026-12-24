//! The rows of the first start's box, from what was found.
use super::*;

#[test]
fn programs_of_one_folder_share_a_row_and_the_registry_is_explained() {
    let home = Path::new("/made/home");
    let at = |path: &str| home.join(path);
    let first = First {
        programs: vec![
            ("cargo".into(), at(".local/bin")),
            ("node".into(), at("node/bin")),
            ("rg".into(), at(".local/bin")),
        ],
        folders: vec![at(".cargo/registry/index"), at(".local/bin")],
        left_out: vec![at("tools/lib")],
        untold: Vec::new(),
        already: 2,
    };
    let offer = box_of(&first, home);
    let row = |names: &str, folder: &str| (names.to_owned(), folder.to_owned());
    assert_eq!(
        offer.programs,
        [row("cargo, rg", "~/.local/bin"), row("node", "~/node/bin")]
    );
    assert_eq!(offer.folders, ["~/.cargo/registry/index", "~/.local/bin"]);
    assert_eq!(offer.also.as_deref(), Some(ALSO));
    assert_eq!(offer.already, 2);
    assert_eq!(
        offer.left_out,
        ["~/tools/lib, which may hold a sign-in. Programs that need it may not start."]
    );
}

#[test]
fn a_lib_that_holds_npm_is_said_to_stop_npm() -> Result<(), std::io::Error> {
    let at = writfold_runtime::testdir::Dir::new("offer-npm")?;
    let home = std::fs::canonicalize(at.path())?;
    let real = home.join("node/lib/node_modules/npm/bin/npm-cli.js");
    std::fs::create_dir_all(home.join("node/lib/node_modules/npm/bin"))?;
    std::fs::create_dir_all(home.join("node/bin"))?;
    std::fs::write(&real, "")?;
    std::os::unix::fs::symlink(&real, home.join("node/bin/npm"))?;
    let first = First {
        left_out: vec![home.join("node/lib")],
        ..First::default()
    };
    let says = "~/node/lib, which may hold a sign-in. npm will not run in commands yet, nor a node that loads from there.";
    assert_eq!(box_of(&first, &home).left_out, [says]);
    Ok(())
}
