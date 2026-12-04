//! The members of a kept `writfold-manifest/1` and the units made from
//! them (#156, #166, #375): one per unordered pair of members
//! ([`writfold_core::units::pairs`]), named `<id>~<id>`, or one per member
//! ([`writfold_core::listing::each`]), named by its id. Reading the
//! manifest and naming units are tested here; which units there are is
//! the kernels'.
use super::spec::Item;
use writfold_core::bind::Need;

/// One member of a kept manifest.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Member {
    pub id: String,
    pub path: String,
    pub digest: String,
}

/// What a kept file says, read as `writfold-manifest/1`.
pub(super) struct Read {
    pub(super) complete: bool,
    pub(super) members: Vec<Member>,
    pub(super) seed: Option<String>,
    pub(super) seed_path: Option<String>,
}

fn text(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|t| t.as_str()).map(str::to_owned)
}

/// The manifest in `bytes`, its members sorted by id.
pub(super) fn manifest(bytes: &[u8]) -> Result<Read, String> {
    let v: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("not JSON ({e})"))?;
    if text(&v, "schema").as_deref() != Some(crate::verbs::impact_manifest::SCHEMA) {
        return Err(format!(
            "its schema is not {}",
            crate::verbs::impact_manifest::SCHEMA
        ));
    }
    let list = (v.get("members").and_then(|m| m.as_array())).ok_or("no members list")?;
    let mut members: Vec<Member> = (list.iter())
        .map(|m| {
            Some(Member {
                id: text(m, "id")?,
                path: text(m, "path")?,
                digest: text(m, "digest")?,
            })
        })
        .collect::<Option<Vec<Member>>>()
        .ok_or("a member has no id, path or digest")?;
    members.sort_by(|x, y| x.id.cmp(&y.id));
    Ok(Read {
        complete: text(&v, "coverage").as_deref() == Some("complete"),
        members,
        seed: text(&v, "seed_digest"),
        seed_path: text(&v, "seed_path"),
    })
}

/// The first unit name two members would share: an id with `~`, an id
/// listed twice, or two ids whose row files would have one name (each `/`
/// is written `_`, #375).
pub(super) fn same_name(members: &[Member]) -> Option<String> {
    let tilde = members.iter().find(|m| m.id.contains('~'));
    let twice = (members.windows(2)).find_map(|w| match w {
        [x, y] if x.id == y.id => Some(x),
        _ => None,
    });
    let mut files: Vec<(String, &Member)> = (members.iter())
        .map(|m| (super::cover::file_item(&m.id), m))
        .collect();
    files.sort_by(|x, y| x.0.cmp(&y.0));
    let filed = files.windows(2).find_map(|w| match w {
        [x, y] if x.0 == y.0 => Some(x.1),
        _ => None,
    });
    tilde.or(twice).or(filed).map(|m| m.id.clone())
}

/// One unit per pair of members.
fn unit(a: &str, b: &str) -> Item {
    Item {
        id: format!("{a}~{b}"),
        text: format!("{a} and {b} are consistent"),
        required: true,
        na: false,
        none: false,
        snapshot: false,
        need: Need::Own,
        from: Vec::new(),
        agents: Vec::new(),
    }
}

/// One unit per member.
fn member(id: &str) -> Item {
    Item {
        id: id.to_owned(),
        text: format!("{id} is reviewed"),
        ..unit(id, id)
    }
}

/// The units of the members `ids` (sorted): one per pair, or with `each`
/// one per member; none over the cap.
pub(super) fn units(ids: &[&str], each: bool) -> Vec<Item> {
    if each {
        let all = writfold_core::listing::each(ids.len()).unwrap_or_default();
        return (all.iter())
            .filter_map(|i| Some(member(ids.get(*i)?)))
            .collect();
    }
    let pairs = writfold_core::units::pairs(ids.len()).unwrap_or_default();
    (pairs.iter())
        .filter_map(|(a, b)| Some(unit(ids.get(*a)?, ids.get(*b)?)))
        .collect()
}

/// The digest of the members a checklist's items were made from: their
/// ids, paths and digests, in order.
pub(super) fn members_digest(members: &[Member]) -> String {
    let text: String = (members.iter())
        .map(|m| format!("{}\t{}\t{}\n", m.id, m.path, m.digest))
        .collect();
    crate::deliver::candidate::sha(text.as_bytes())
}
