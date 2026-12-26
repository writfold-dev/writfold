//! The toolchain map (#415). Being further out is necessary but not
//! sufficient: a consumer must name the exact libraries it needs.
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ring {
    Kernel,
    Domain,
    Adapter,
    /// What a file's bytes mean (#104): above the codecs it reads with,
    /// below the KB that indexes what it says.
    Records,
    Composition,
    Presentation,
    Application,
    Tool,
}

// The positions are the discriminants of Ring. TAU-T004 alone cannot
// detect removal of the workspace opt-in or a move to another legal layer.
pub const LAYERS: [&str; 8] = [
    "kernel",
    "domain",
    "adapter",
    "records",
    "composition",
    "presentation",
    "application",
    "tool",
];

pub struct Place {
    ring: Ring,
    imports: &'static [&'static str],
}

pub fn place(name: &str) -> Option<Place> {
    use Ring::*;
    let (ring, imports): (_, &'static [&str]) = match name {
        "writfold-core" => (Kernel, &[]),
        "writfold-domain" => (Domain, &[]),
        "writfold-runtime" => (Adapter, &["writfold-domain"]),
        "writfold-sources" => (Adapter, &["writfold-domain", "writfold-core"]),
        "writfold-records" => (Records, &["writfold-sources"]),
        "writfold-kb" => (
            Composition,
            &[
                "writfold-records",
                "writfold-domain",
                "writfold-sources",
                "writfold-runtime",
                "writfold-core",
            ],
        ),
        "writfold-app" => (Presentation, &["writfold-kb"]),
        "writfold" => (Application, &["writfold-app"]),
        // The harness engine is pure: Core's kernels and nothing else. Core
        // never depends on it, so Core stays usable under any other harness.
        "writfold-harness" => (Composition, &["writfold-core"]),
        // The view draws what the engine did and, of a plan (#1654), the
        // typed facts the KB read: the types are the domain's, inward of it.
        // This edge holds only while the domain does no IO and names
        // nothing of the KB.
        "writfold-harness-view" => (
            Presentation,
            &["writfold-harness", "writfold-syntax", "writfold-domain"],
        ),
        // Text and a language in, spans out (#1457): no crate of ours below
        // it, and only the view draws with it.
        "writfold-syntax" => (Domain, &[]),
        // The harness's `kb` tool parses and runs a verb line in process
        // through `writfold-app`, the verbs' library (simplification RFC);
        // it never depends on the `writfold` application itself. The `run`
        // tool shares the containment adapter in `writfold-runtime`.
        "writfold-agent" => (
            Application,
            &[
                "writfold-core",
                "writfold-kb",
                "writfold-app",
                "writfold-runtime",
                "writfold-harness",
                "writfold-harness-view",
                "writfold-fetch",
            ],
        ),
        // The crawler is a sibling application: the kernel's decisions and the
        // shared snapshot format and citations, never the KB or its index.
        "writfold-crawl" => (
            Application,
            &["writfold-core", "writfold-sources", "writfold-fetch"],
        ),
        // The one fetch path (#677): the crawler and the agent's `web` tool
        // both fetch through it. It reads no KB and knows no application.
        "writfold-fetch" => (Composition, &["writfold-core", "writfold-sources"]),
        "writfold-xtask" => (Tool, &[]),
        _ => return None,
    };
    Some(Place { ring, imports })
}

impl Place {
    pub fn layer(&self) -> Option<&'static str> {
        LAYERS.get(self.ring as usize).copied()
    }

    pub fn located(&self, root: &Path, name: &str, manifest: &Path) -> bool {
        let tree = match self.ring {
            Ring::Application => "apps",
            Ring::Tool => "tools",
            _ => "crates",
        };
        root.join(tree).join(name).join("Cargo.toml") == manifest
    }

    // Examples and integration tests don't introduce installed commands.
    // A second product needs its own manifest, not a sibling in src/bin/.
    pub fn targets_match(&self, name: &str, package: &Value) -> Result<bool, String> {
        let targets = package["targets"].as_array().ok_or("targets missing")?;
        let mut bins = targets.iter().filter(|target| target["kind"][0] == "bin");
        let first = bins.next();
        Ok(match self.ring {
            Ring::Application | Ring::Tool => {
                first.is_some_and(|bin| bin["name"] == name) && bins.next().is_none()
            }
            _ => first.is_none(),
        })
    }

    pub fn permits(&self, target: &str) -> bool {
        self.imports.contains(&target)
            && place(target).is_some_and(|p| p.ring < self.ring && p.ring < Ring::Application)
    }
}

/// Review by package name, independently of the workspace lockfile: a
/// dependency of a sibling app is not automatically admitted to the KB.
pub fn kb_dependency(name: &str) -> bool {
    include_str!("writfold-dependencies.txt")
        .split_ascii_whitespace()
        .any(|entry| entry == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_checks_placement_and_transitive_dependencies() -> Result<(), String> {
        use serde_json::json;
        let mut metadata = json!({
            "workspace_root": "/work",
            "metadata": {"tauten":{"layers":LAYERS}},
            "workspace_members": ["cli"],
            "packages": [
                {"id":"cli", "name":"writfold", "dependencies":[],
                 "targets":[{"kind":["bin"], "name":"writfold"}],
                 "metadata":{"tauten":{"layer":"application"}},
                 "manifest_path":"/work/apps/writfold/Cargo.toml"},
                {"id":"lib", "name":"clap"},
                {"id":"transitive", "name":"syn"}
            ],
            "resolve":{"nodes":[
                {"id":"cli", "deps":[{"pkg":"lib"}]},
                {"id":"lib", "deps":[{"pkg":"transitive"}]},
                {"id":"transitive", "deps":[]}
            ]}
        });
        let mut findings = Vec::new();
        crate::graph::check(&metadata, &mut findings)?;
        assert!(findings.is_empty());
        metadata["metadata"]["tauten"]["layers"] = json!([]);
        metadata["packages"][0]["metadata"]["tauten"]["layer"] = json!("tool");
        crate::graph::check(&metadata, &mut findings)?;
        assert!(findings.iter().any(|d| d["rule"] == "layer-order"));
        assert!(findings.iter().any(|d| d["rule"] == "layer-owner"));
        findings.clear();
        metadata["packages"][0]["targets"] = json!([
            {"kind":["bin"], "name":"writfold"}, {"kind":["bin"], "name":"extra"}
        ]);
        crate::graph::check(&metadata, &mut findings)?;
        assert!(findings.iter().any(|d| d["rule"] == "binary-owner"));
        findings.clear();
        metadata["packages"][0]["manifest_path"] = json!("/work/crates/writfold/Cargo.toml");
        metadata["packages"][2]["name"] = json!("rustls");
        crate::graph::check(&metadata, &mut findings)?;
        assert!(findings.iter().any(|d| d["rule"] == "placement"));
        assert!(findings.iter().any(|d| d["rule"] == "kb-dependency"));
        Ok(())
    }

    #[test]
    fn only_the_agent_and_the_crawler_link_a_network_client() -> Result<(), String> {
        use serde_json::json;
        let metadata = |name: &str, dir: &str| {
            json!({
                "workspace_root": "/work",
                "metadata": {"tauten":{"layers":LAYERS}},
                "workspace_members": ["app"],
                "packages": [
                    {"id":"app", "name":name, "dependencies":[],
                     "targets":[{"kind":["bin"], "name":name}],
                     "metadata":{"tauten":{"layer":"application"}},
                     "manifest_path":format!("/work/{dir}/Cargo.toml")},
                    {"id":"http", "name":"ureq"},
                    {"id":"tls", "name":"rustls"}
                ],
                "resolve":{"nodes":[
                    {"id":"app", "deps":[{"pkg":"http"}]},
                    {"id":"http", "deps":[{"pkg":"tls"}]},
                    {"id":"tls", "deps":[]}
                ]}
            })
        };
        let network = |name: &str, dir: &str| -> Result<usize, String> {
            let mut found = Vec::new();
            crate::graph::check(&metadata(name, dir), &mut found)?;
            Ok(found
                .iter()
                .filter(|d| d["rule"] == "network-dependency")
                .count())
        };
        assert_eq!(network("writfold", "apps/writfold")?, 2);
        assert_eq!(network("writfold-crawl", "apps/writfold-crawl")?, 0);
        assert_eq!(network("writfold-agent", "apps/writfold-agent")?, 0);
        Ok(())
    }

    #[test]
    fn agent_consumes_core_without_coupling_the_applications() -> Result<(), String> {
        let agent = place("writfold-agent").ok_or("unclassified agent")?;
        assert!(agent.permits("writfold-kb") && agent.permits("writfold-app"));
        for name in ["writfold", "writfold-xtask"] {
            assert!(!agent.permits(name));
            assert!(
                !place(name)
                    .ok_or("unclassified peer")?
                    .permits("writfold-agent")
            );
        }
        assert!(!kb_dependency("writfold-agent"));
        Ok(())
    }

    #[test]
    fn the_crawler_shares_the_format_and_never_reads_the_kb() -> Result<(), String> {
        let crawl = place("writfold-crawl").ok_or("unclassified crawler")?;
        assert!(crawl.permits("writfold-core") && crawl.permits("writfold-sources"));
        for name in ["writfold-kb", "writfold-app", "writfold", "writfold-agent"] {
            assert!(!crawl.permits(name), "{name}");
            assert!(
                !place(name)
                    .ok_or("unclassified peer")?
                    .permits("writfold-crawl")
            );
        }
        assert!(!kb_dependency("writfold-crawl"));
        Ok(())
    }

    #[test]
    fn core_never_depends_on_the_harness() -> Result<(), String> {
        let harness = place("writfold-harness").ok_or("unclassified harness")?;
        assert!(harness.permits("writfold-core"));
        assert!(!harness.permits("writfold-kb"));
        let view = place("writfold-harness-view").ok_or("unclassified view")?;
        assert!(view.permits("writfold-harness"));
        let agent = place("writfold-agent").ok_or("unclassified agent")?;
        assert!(agent.permits("writfold-harness") && agent.permits("writfold-harness-view"));
        let core = [
            "writfold-core",
            "writfold-domain",
            "writfold-sources",
            "writfold-runtime",
            "writfold-kb",
            "writfold-app",
            "writfold",
        ];
        for name in core {
            let place = place(name).ok_or("unclassified core package")?;
            assert!(!place.permits("writfold-harness"), "{name}");
            assert!(!place.permits("writfold-harness-view"), "{name}");
        }
        Ok(())
    }

    #[test]
    fn an_allowlist_edit_cannot_admit_an_outward_edge_or_a_binary() {
        let wrong = Place {
            ring: Ring::Adapter,
            imports: &["writfold-kb", "writfold-domain"],
        };
        assert!(!wrong.permits("writfold-kb"));
        assert!(wrong.permits("writfold-domain"));
        let tool = Place {
            ring: Ring::Tool,
            imports: &["writfold"],
        };
        assert!(!tool.permits("writfold"));
    }
}
