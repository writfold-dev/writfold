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
        refused: vec![(at("tools/lib/libx.so.1"), "it does not read as a library")],
        already: 2,
    };
    let offer = box_of(&first, home);
    let row = |names: &str, folder: &str| (names.to_owned(), folder.to_owned());
    assert_eq!(
        offer.programs,
        [row("cargo, rg", "~/.local/bin"), row("node", "~/node/bin")]
    );
    let folders: Vec<&str> = offer.folders.iter().map(|g| g.folder.as_str()).collect();
    assert_eq!(folders, ["~/.cargo/registry/index", "~/.local/bin"]);
    assert_eq!(offer.yes, "Yes, show these 2 folders");
    assert_eq!(offer.also.as_deref(), Some(ALSO));
    assert_eq!(offer.already, 2);
    assert_eq!(
        offer.left_out,
        [
            "~/tools/lib, which may hold a sign-in. Programs that need it may not start.",
            "~/tools/lib/libx.so.1: not shown, it does not read as a library."
        ]
    );
}
