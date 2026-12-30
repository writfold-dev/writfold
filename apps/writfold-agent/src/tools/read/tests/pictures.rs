//! Tests of `read` on pictures: PNG storage, range/plain refusal, JPEG and
//! non-Yes path-only, huge file never read whole, and `DenyLeavesNothing`.
use super::*;
use crate::pictures::{LIMITS, Pictures, tests::png_bytes};
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Allowed, Call, Coverage, Status, Tool};
use writfold_harness::wants::Places;
use writfold_runtime::testdir::Dir;

struct NoPlaces;
impl Places for NoPlaces {
    fn path(&self, _: AgentId, _: &str) -> (writfold_harness::wants::At, Vec<String>) {
        (writfold_harness::wants::At::Tree, Vec::new())
    }
}

fn make_read(tree: PathBuf, pics: Pictures) -> Read {
    Read {
        tree: tree.clone(),
        kb: tree.join(".writfold"),
        trees: crate::trees::Trees::default(),
        work: crate::work::Folders::default(),
        seen: crate::seen::Seen::default(),
        retained: Retained::default(),
        pins: Pins::default(),
        pictures: pics,
    }
}

fn run_read(tool: &Read, c: &Call, allow_read: bool) -> (Outcome, Vec<String>) {
    let mut lines = Vec::new();
    let allowed = Allowed::host(Vec::new());
    let places = NoPlaces;
    let claims = if allow_read {
        Claims::unchecked(c, &allowed, &places)
    } else {
        Claims::new(c, &allowed, &places)
    };
    let out = tool.run(c, &claims, &mut |line| lines.push(line.to_owned()));
    (out, lines)
}

#[test]
fn read_stores_png_sets_unknown_coverage_and_never_marks_seen() -> Result<(), String> {
    let guard = Dir::new("read-pic-ok").map_err(|e| e.to_string())?;
    let png = png_bytes(1280, 800, 212 * 1024);
    std::fs::create_dir_all(guard.join("docs")).map_err(|e| e.to_string())?;
    std::fs::write(guard.join("docs/mock.png"), &png).map_err(|e| e.to_string())?;

    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let tool = make_read(guard.to_path_buf(), pics.clone());

    let (out, progress) = run_read(&tool, &call("docs/mock.png", ""), true);
    assert_eq!(out.status, Status::Ok);
    assert!(progress.is_empty());
    assert_eq!(out.receipt.coverage, Coverage::Unknown);
    assert_eq!(out.pictures.len(), 1);
    assert_eq!(out.pictures[0].width, 1280);
    assert_eq!(out.pictures[0].height, 800);
    assert_eq!(out.pictures[0].bytes, 212 * 1024);
    assert!(out.text.contains("PNG"));
    assert!(out.text.contains("1280\u{00d7}800"));
    assert!(out.text.contains("212 KiB"));
    assert!(!out.text.contains("KB") && !out.text.contains("MB"));
    assert!(out.text.contains("not an instruction"));
    assert_eq!(pics.read_verified(&out.pictures[0].digest), Some(png));
    let canon = std::fs::canonicalize(guard.join("docs/mock.png")).map_err(|e| e.to_string())?;
    assert!(tool.seen.read(AgentId::MAIN, &canon).is_none());
    Ok(())
}

#[test]
fn read_refuses_range_and_plain_on_picture() -> Result<(), String> {
    let guard = Dir::new("read-pic-range").map_err(|e| e.to_string())?;
    std::fs::write(guard.join("mock.png"), png_bytes(64, 64, 64)).map_err(|e| e.to_string())?;
    let pics = Pictures::in_dir(guard.join("store"));
    pics.set_default_model("gpt-6.3-astra");
    let tool = make_read(guard.to_path_buf(), pics);

    for args in ["L1-L5", "plain"] {
        let (out, progress) = run_read(&tool, &call("mock.png", args), true);
        assert_eq!(out.status, Status::Error, "args={args}");
        assert!(out.text.contains("a picture has no lines"), "{}", out.text);
        assert!(out.text.contains("next: read mock.png"), "{}", out.text);
        assert!(out.pictures.is_empty());
        assert_eq!(progress.len(), 2, "expected ✗ + next progress lines");
    }
    Ok(())
}

#[test]
fn read_jpeg_and_non_yes_model_return_path_only_and_store_nothing() -> Result<(), String> {
    let guard = Dir::new("read-pic-pathonly").map_err(|e| e.to_string())?;
    let mut jpg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpg.resize(48 * 1024, 0x11);
    std::fs::write(guard.join("photo.jpg"), &jpg).map_err(|e| e.to_string())?;
    std::fs::write(guard.join("mock.png"), png_bytes(32, 32, 48 * 1024))
        .map_err(|e| e.to_string())?;

    let store_dir = guard.join("store");
    let pics = Pictures::in_dir(store_dir.clone());
    pics.set_default_model("gpt-6.3-astra");
    let tool = make_read(guard.to_path_buf(), pics.clone());

    let (out, _) = run_read(&tool, &call("photo.jpg", ""), true);
    assert_eq!(out.status, Status::Ok);
    assert!(out.pictures.is_empty());
    assert!(
        out.text
            .contains("path only: an image, 48 KiB: only PNG is sent"),
        "{}",
        out.text
    );

    pics.set_default_model("unknown-no-images-model");
    let (out2, _) = run_read(&tool, &call("mock.png", ""), true);
    assert_eq!(out2.status, Status::Ok);
    assert!(out2.pictures.is_empty());
    assert!(
        out2.text
            .contains("path only: an image, 48 KiB: this model takes no pictures"),
        "{}",
        out2.text
    );
    assert!(!store_dir.exists());
    Ok(())
}

#[test]
fn huge_png_is_refused_by_metadata_without_reading_whole_and_deny_leaves_nothing()
-> Result<(), String> {
    let guard = Dir::new("read-pic-huge").map_err(|e| e.to_string())?;
    // Create an 8 MiB sparse PNG file (valid 24-byte header, length 8 MiB).
    let huge_path = guard.join("huge.png");
    let file = std::fs::File::create(&huge_path).map_err(|e| e.to_string())?;
    use std::io::Write;
    let mut file = file;
    file.write_all(&png_bytes(100, 100, 24))
        .map_err(|e| e.to_string())?;
    file.set_len(8 * LIMITS.bytes).map_err(|e| e.to_string())?;
    drop(file);

    let store_dir = guard.join("store");
    let pics = Pictures::in_dir(store_dir.clone());
    pics.set_default_model("gpt-6.3-astra");
    let tool = make_read(guard.to_path_buf(), pics);

    // Huge PNG refused immediately with MiB wording and nothing stored.
    let (out, progress) = run_read(&tool, &call("huge.png", ""), true);
    assert_eq!(out.status, Status::Error);
    assert!(
        out.text.contains("8 MiB") && out.text.contains("1 MiB"),
        "{}",
        out.text
    );
    assert!(
        !out.text.contains("MB") && !out.text.contains("KB"),
        "{}",
        out.text
    );
    assert!(progress.first().is_some_and(|l| l.starts_with("\u{2717} ")));
    assert!(progress.get(1).is_some_and(|l| l.starts_with("next: ")));
    assert!(!store_dir.exists());

    // Valid PNG read with denied claim leaves store untouched.
    std::fs::write(guard.join("small.png"), png_bytes(64, 64, 64)).map_err(|e| e.to_string())?;
    let (denied, _) = run_read(&tool, &call("small.png", ""), false);
    assert_eq!(denied.status, Status::Error);
    assert!(!store_dir.exists());
    Ok(())
}
