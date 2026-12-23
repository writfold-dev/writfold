//! A vocabulary with one mistake for each pass of #291, written to the
//! work tree (no commit: `kb lint` reads files only). Each file's name
//! says the mistake it holds.
use super::{TestResult, World};

pub const HEAD: &str = "schema = \"writfold-asset-kind/1\"\n";

/// `(path under .writfold/vocabulary, text)`.
pub fn files() -> Vec<(&'static str, String)> {
    let kind = |name: &str, body: &str| {
        format!("{HEAD}kind = \"{name}\"\ndescription = \"A {name}\"\n{body}")
    };
    let relation = |name: &str, body: &str| {
        format!(
            "schema = \"writfold-relation/1\"\nrelation = \"{name}\"\ndescription = \"The {name}\"\n{body}"
        )
    };
    vec![
        (
            "kinds/workload.toml",
            kind(
                "workload",
                "lifecycle = \"svc\"\n\n[field.criticality]\ntype = \"string\"\nenum = [\"low\", \"medium\", \"high\"]\n\n[field.latency_budget_ms]\ntype = \"integer\"\nminimum = 0\n",
            ),
        ),
        // An enum value the parent does not allow; a type the parent does not have;
        // `required` naming a key no field declares.
        (
            "kinds/service.toml",
            kind(
                "service",
                "is_a = \"workload\"\nrequired = [\"criticalty\"]\n\n[field.criticality]\ntype = \"string\"\nenum = [\"low\", \"extreme\"]\n\n[field.latency_budget_ms]\ntype = \"string\"\n",
            ),
        ),
        // `is_a` and `lifecycle` that name nothing declared.
        (
            "kinds/batch.toml",
            kind("batch", "is_a = \"wokload\"\nlifecycle = \"sv\"\n"),
        ),
        // A loop of two.
        ("kinds/ring-a.toml", kind("ring-a", "is_a = \"ring-b\"\n")),
        ("kinds/ring-b.toml", kind("ring-b", "is_a = \"ring-a\"\n")),
        // The file name disagrees with the declared name.
        ("kinds/named.toml", kind("other", "")),
        // `minimum` above `maximum`.
        (
            "kinds/bounds.toml",
            kind(
                "bounds",
                "[field.size]\ntype = \"integer\"\nminimum = 10\nmaximum = 5\n",
            ),
        ),
        // `type` and `enum` disagree; a bound on a string.
        (
            "kinds/mismatch.toml",
            kind(
                "mismatch",
                "[field.size]\ntype = \"integer\"\nenum = [\"small\", \"large\"]\n\n[field.title]\ntype = \"string\"\nminimum = 1\n",
            ),
        ),
        // An unknown type.
        (
            "kinds/typo.toml",
            kind("typo", "[field.size]\ntype = \"integr\"\n"),
        ),
        // `format` on an integer; an `enum` word not of the format; `required`
        // naming a nullable field.
        (
            "kinds/forms.toml",
            kind(
                "forms",
                "required = [\"due\"]\n\n[field.count]\ntype = \"integer\"\nformat = \"date\"\n\n[field.due]\ntype = \"string\"\nformat = \"date\"\nnullable = true\nenum = [\"soon\"]\n\n[field.at]\ntype = \"string\"\nformat = \"datetime\"\n",
            ),
        ),
        // A subkind with another format, and `null` its parent does not allow.
        (
            "kinds/later.toml",
            kind(
                "later",
                "is_a = \"forms\"\n\n[field.at]\ntype = \"string\"\nformat = \"date\"\nnullable = true\n",
            ),
        ),
        ("kinds/cluster.toml", kind("cluster", "")),
        // A kind no file declares.
        (
            "relations/hosts.toml",
            relation("hosts", "from = [\"clustre\"]\nto = [\"service\"]\n"),
        ),
        // A bad `each_from`.
        (
            "relations/owns.toml",
            relation("owns", "from = [\"cluster\"]\nto = [\"service\"]\neach_from = \"atmost-one\"\n"),
        ),
        // An unreachable state; a dead end; an edge in both lists; a `[needs]` key that is no edge.
        (
            "lifecycles/svc.toml",
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"deprecated\", \"retired\", \"orphan\", \"limbo\"]\nedges = [\"planned -> active\", \"active -> deprecated\", \"active -> limbo\", \"orphan -> active\"]\npast = [\"deprecated -> retired\", \"active -> deprecated\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n\"active -> deprecatd\" = [\"gate:review\"]\n\"planned -> retired\" = [\"gate:review\"]\n".to_owned(),
        ),
    ]
}

/// Write `files` under the KB's vocabulary directory.
pub fn write(w: &World, files: &[(&str, String)]) -> TestResult {
    for (path, text) in files {
        let full = w.kb.join(".writfold/vocabulary").join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, text)?;
    }
    Ok(())
}

/// The mistakes of `items` and `to` (#940).
pub fn listed() -> Vec<(&'static str, String)> {
    let kind = |name: &str, body: &str| {
        format!("{HEAD}kind = \"{name}\"\ndescription = \"A {name}\"\n{body}")
    };
    vec![
        // `items` on a string; `to` on a string; a `to` kind no file declares.
        (
            "kinds/lists.toml",
            kind(
                "lists",
                "[field.one]\ntype = \"string\"\nitems = \"string\"\n\n[field.two]\ntype = \"string\"\nto = [\"cluster\"]\n\n[field.lead]\ntype = \"ref\"\nto = [\"clustre\"]\n\n[field.tags]\ntype = \"list\"\nitems = \"ref\"\nto = [\"cluster\"]\n\n[field.boss]\ntype = \"ref\"\nto = [\"cluster\"]\n",
            ),
        ),
        // A pair whose kinds no file declares.
        (
            "relations/needs.toml",
            format!(
                "schema = \"writfold-relation/1\"\nrelation = \"needs\"\ndescription = \"The needs\"\n{}",
                "pairs = [\"clustre -> cluster\", \"cluster -> nothing\"]\n"
            ),
        ),
        // A subkind with other items, a `to` outside its parent's, and no `to`.
        (
            "kinds/listed.toml",
            kind(
                "listed",
                "is_a = \"lists\"\n\n[field.tags]\ntype = \"list\"\nitems = \"string\"\n\n[field.boss]\ntype = \"ref\"\nto = [\"forms\"]\n\n[field.lead]\ntype = \"ref\"\n",
            ),
        ),
    ]
}
