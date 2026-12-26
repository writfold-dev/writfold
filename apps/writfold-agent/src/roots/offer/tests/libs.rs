//! A node that loads libraries from its own `lib`, which may not be shown
//! (#1112): each library is named, and nothing else there.
use super::super::stands;
use super::*;
use crate::roots::Machine;

/// A 64-bit ELF file that needs `needed` and says to look at `rpath`.
fn elf(needed: &[&str], rpath: &str) -> Vec<u8> {
    let mut strings = vec![0];
    let mut entries: Vec<(u64, u64)> = Vec::new();
    let tagged = needed.iter().map(|name| (1, *name));
    let search = (!rpath.is_empty()).then_some((15, rpath));
    for (tag, value) in tagged.chain(search) {
        entries.push((tag, strings.len() as u64));
        strings.extend_from_slice(value.as_bytes());
        strings.push(0);
    }
    // Header, two program headers, the dynamic entries, the strings.
    let dynamic = 64 + 2 * 56;
    let size = (entries.len() as u64 + 2) * 16;
    let table = dynamic + size;
    entries.extend([(5, table), (0, 0)]);
    let mut out = b"\x7fELF\x02\x01\x01".to_vec();
    out.resize(64, 0);
    out[32..40].copy_from_slice(&64u64.to_le_bytes());
    out[54..56].copy_from_slice(&56u16.to_le_bytes());
    out[56..58].copy_from_slice(&2u16.to_le_bytes());
    let whole = table + strings.len() as u64;
    for (kind, at, bytes) in [(1u64, 0, whole), (2, dynamic, size)] {
        for word in [kind, at, at, at, bytes, bytes, 0] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
    for (tag, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend(strings);
    out
}

fn put(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    std::fs::write(file, bytes)?;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

/// `PREFIX/bin/node`, which loads `libnode`, which loads a link `libuv` and
/// the system's `libc`, beside an npm with its `.npmrc`.
fn node(at: &At, prefix: &str, libuv: &str) -> std::io::Result<PathBuf> {
    let prefix = at.home.join(prefix);
    let lib = prefix.join("lib");
    put(
        &prefix.join("bin/node"),
        &elf(&["libnode.so.1", "libc.so.6"], "$ORIGIN/../lib"),
    )?;
    put(&lib.join("libnode.so.1"), &elf(&[libuv], "$ORIGIN"))?;
    put(&lib.join(format!("{libuv}.0")), &elf(&[], ""))?;
    symlink(format!("{libuv}.0"), lib.join(libuv))?;
    put(&lib.join("libunused.so"), &elf(&[], ""))?;
    put(&lib.join("node_modules/npm/.npmrc"), b"made")?;
    Ok(prefix)
}

fn machine(prefix: &Path) -> Machine {
    Machine {
        path: vec![prefix.join("bin")],
        ..Machine::default()
    }
}

#[test]
fn the_first_box_names_each_library_and_not_the_lib_that_holds_them() -> TestResult {
    let at = at("libs")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let shared = session(&at, true);
    let asked = shared.first(&machine(&prefix)).ok_or("asked")?;
    let lib = prefix.join("lib");
    let named = [
        prefix.join("bin"),
        lib.join("libnode.so.1"),
        lib.join("libuv.so.1"),
    ];
    assert_eq!(asked.folders, named);
    assert!(asked.left_out.is_empty(), "{:?}", asked.left_out);
    shared.answer_first(&asked, true);
    assert_eq!(shared.now().bind, named);
    assert_eq!(shared.now().path, [prefix.join("bin")]);
    // The next start has them, and asks nothing.
    let next = session(&at, true);
    assert_eq!(next.now().bind, named);
    assert_eq!(next.first(&machine(&prefix)), None);
    Ok(())
}

#[test]
fn a_lib_with_no_credential_file_is_named_whole() -> TestResult {
    let at = at("libs-whole")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    std::fs::remove_file(prefix.join("lib/node_modules/npm/.npmrc"))?;
    let asked = session(&at, true).first(&machine(&prefix)).ok_or("asked")?;
    assert_eq!(asked.folders, [prefix.join("bin"), prefix.join("lib")]);
    Ok(())
}

#[test]
fn a_library_linked_elsewhere_is_never_named_and_the_lib_is_said_left_out() -> TestResult {
    let at = at("libs-link")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let secret = at.home.join(".ssh/id");
    put(&secret, &elf(&[], ""))?;
    let libuv = prefix.join("lib/libuv.so.1");
    std::fs::remove_file(&libuv)?;
    symlink(&secret, &libuv)?;
    let asked = session(&at, true).first(&machine(&prefix)).ok_or("asked")?;
    let lib = prefix.join("lib");
    assert_eq!(
        asked.folders,
        [prefix.join("bin"), lib.join("libnode.so.1")]
    );
    assert_eq!(asked.left_out, std::slice::from_ref(&lib));
    let why = "it is a link to no library file beside it";
    assert_eq!(asked.refused, [(lib.join("libuv.so.1"), why)]);
    Ok(())
}

#[test]
fn a_kept_library_that_becomes_a_link_elsewhere_is_not_bound() -> TestResult {
    let at = at("libs-moved")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let shared = session(&at, true);
    let asked = shared.first(&machine(&prefix)).ok_or("asked")?;
    shared.answer_first(&asked, true);
    let secret = at.home.join(".netrc");
    std::fs::write(&secret, "made")?;
    let libuv = prefix.join("lib/libuv.so.1");
    std::fs::remove_file(&libuv)?;
    symlink(&secret, &libuv)?;
    assert!(!stands(&libuv));
    // Neither in the session that said yes nor in the next.
    for roots in [shared.now(), session(&at, true).now()] {
        assert!(!roots.tools().bind.contains(&libuv), "{:?}", roots.bind);
    }
    Ok(())
}

#[test]
fn an_updated_node_is_asked_about_again() -> TestResult {
    let at = at("libs-update")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let shared = session(&at, true);
    let asked = shared.first(&machine(&prefix)).ok_or("asked")?;
    shared.answer_first(&asked, true);
    // The same prefix, a new soname.
    put(
        &prefix.join("lib/libnode.so.1"),
        &elf(&["libuv.so.2"], "$ORIGIN"),
    )?;
    put(&prefix.join("lib/libuv.so.2"), &elf(&[], ""))?;
    let again = session(&at, true).first(&machine(&prefix)).ok_or("asked")?;
    assert_eq!(again.folders, [prefix.join("lib/libuv.so.2")]);
    // A new prefix: all of it.
    let new = node(&at, "store/b", "libuv.so.1")?;
    let again = session(&at, true).first(&machine(&new)).ok_or("asked")?;
    assert_eq!(again.folders.len(), 3, "{:?}", again.folders);
    Ok(())
}

/// Mid-session there is one question of 300 characters: it says how many
/// files and from where.
#[test]
fn a_program_met_later_says_how_many_library_files_it_asks_for() -> TestResult {
    let at = at("libs-met")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &prefix.join("bin/node")).ok_or("asked")?;
    assert_eq!(
        words,
        "gh loads 2 library files from ~/store/a/lib and the folders ~/store/a/bin. Show those files, no other there, read-only in this project, until you remove them?"
    );
    Ok(())
}

/// A yes to a library's link is kept with the file it led to: one that
/// leads elsewhere is not bound, is said, and is asked about again.
#[test]
fn a_yes_to_a_librarys_link_holds_for_the_file_it_led_to() -> TestResult {
    let at = at("libs-led")?;
    std::fs::write(at.tree.join("package.json"), "{}")?;
    let prefix = node(&at, "store/a", "libuv.so.1")?;
    let lib = prefix.join("lib");
    let (name, first) = (lib.join("libuv.so.1"), lib.join("libuv.so.1.0"));
    let shared = session(&at, true);
    let asked = shared.first(&machine(&prefix)).ok_or("asked")?;
    shared.answer_first(&asked, true);
    assert!(shared.now().tools().bind.contains(&name));
    // Another file beside it, under the same name.
    std::fs::copy(&first, lib.join("libuv.so.1.1"))?;
    std::fs::remove_file(&name)?;
    symlink("libuv.so.1.1", &name)?;
    let roots = shared.now();
    assert!(!roots.tools().bind.contains(&name));
    assert_eq!(
        roots.unshown_libraries(),
        [(name.as_path(), "it now leads elsewhere")]
    );
    let again = session(&at, true);
    let asked = again.first(&machine(&prefix)).ok_or("asked again")?;
    assert!(asked.folders.contains(&name), "{:?}", asked.folders);
    Ok(())
}
