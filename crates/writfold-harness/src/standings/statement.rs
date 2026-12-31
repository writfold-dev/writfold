//! Statement-grammar facts carried on [`super::Standings`] (#1354, #1314):
//! every statement read from the operator's and project's harness files
//! with its file and line, plus the scoped command/host/provider/kept-folder
//! rules derived from those statements.
use writfold_core::guard::Decision;
use writfold_core::native::authority::{By, Word};

/// Which of the four statement tables a statement came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementTable {
    Hold,
    Ask,
    Never,
    Only,
}

impl StatementTable {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hold => "hold",
            Self::Ask => "ask",
            Self::Never => "never",
            Self::Only => "only",
        }
    }

    pub fn word(self) -> Word {
        match self {
            Self::Hold => Word::Hold,
            Self::Ask => Word::Ask,
            Self::Never | Self::Only => Word::No,
        }
    }
}

/// The scope kinds accepted by `[hold]`, `[ask]`, `[never]`, `[only]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeKind {
    Change,
    Commit,
    Network,
    Web,
    Read,
    Write,
    Work,
    Outside,
    Push,
    Publish,
    Deliver,
    Model,
    Send,
    Host,
    Report,
}

impl ScopeKind {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "change" => Self::Change,
            "commit" => Self::Commit,
            "network" => Self::Network,
            "web" => Self::Web,
            "read" => Self::Read,
            "write" => Self::Write,
            "work" => Self::Work,
            "outside" => Self::Outside,
            "push" => Self::Push,
            "publish" => Self::Publish,
            "deliver" => Self::Deliver,
            "model" => Self::Model,
            "send" => Self::Send,
            "host" => Self::Host,
            "report" => Self::Report,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Commit => "commit",
            Self::Network => "network",
            Self::Web => "web",
            Self::Read => "read",
            Self::Write => "write",
            Self::Work => "work",
            Self::Outside => "outside",
            Self::Push => "push",
            Self::Publish => "publish",
            Self::Deliver => "deliver",
            Self::Model => "model",
            Self::Send => "send",
            Self::Host => "host",
            Self::Report => "report",
        }
    }
}

/// One parsed statement from a harness file, with its source file and line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileStatement {
    pub table: StatementTable,
    pub own: bool,
    pub file: String,
    pub line: usize,
    pub scope: String,
    pub kind: ScopeKind,
    pub target: Option<String>,
}

/// Where a `/mode` row's deciding statement came from (#1354).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementSource {
    pub file: String,
    pub line: usize,
    pub table: String,
    pub scope: String,
}

/// A kept folder declared under `[[hold]]` with `in = "..."` (#1314).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeptEntry {
    pub tree: String,
    pub path: String,
    pub write: bool,
    pub file: String,
    pub line: usize,
}

/// Statement-scoped rules carried alongside [`super::Standings`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Rules {
    pub statements: Vec<FileStatement>,
    /// `network:<cmd words>` in `[hold]` (operator-only; plain argv only).
    pub held_network_cmds: Vec<Vec<String>>,
    /// `network:<cmd words>` in `[ask]`.
    pub ask_network_cmds: Vec<Vec<String>>,
    /// `network:<cmd words>` in `[never]`, with whether it came from the operator's file.
    pub never_network_cmds: Vec<(Vec<String>, bool)>,
    /// `outside:<cmd words>` in `[ask]`, with whether it came from the operator's file.
    pub ask_outside_cmds: Vec<(Vec<String>, bool)>,
    /// `host:<hostname>` rules (#982, #1354).
    pub held_hosts: Vec<String>,
    pub ask_hosts: Vec<String>,
    pub never_hosts: Vec<String>,
    pub only_hosts: Option<Vec<String>>,
    /// `send:<provider>` rules (#1125, #1354).
    pub held_send: Vec<String>,
    pub ask_send: Vec<String>,
    pub never_send: Vec<String>,
    pub only_send: Option<Vec<String>>,
    /// Kept folders (`read:<dir>` and `work:<dir>`) from operator `[[hold]]` with `in = "..."`.
    pub kept: Vec<KeptEntry>,
}

/// Whether content of this project may be sent to a provider (#1118, #1124, #1125).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderGoes {
    /// Allowed: session's own provider, approved this session, or held via `[hold] send:PROVIDER`.
    Send,
    /// Not yet allowed here, and an operator is present to ask.
    Ask,
    /// Refused: no operator, or denied by `[never]` / `[only]`.
    Refuse,
}

impl Rules {
    /// Decide a host name (`host:<hostname>`) against the declared host rules.
    pub fn host_decision(&self, host: &str) -> Decision {
        let lower = host.to_ascii_lowercase();
        let has = |list: &[String]| list.iter().any(|h| h.eq_ignore_ascii_case(&lower));
        if has(&self.never_hosts) {
            return Decision::Deny;
        }
        if let Some(only) = &self.only_hosts
            && !has(only)
        {
            return Decision::Deny;
        }
        if has(&self.ask_hosts) {
            return Decision::Ask;
        }
        if has(&self.held_hosts) {
            return Decision::Pass;
        }
        Decision::Ask
    }

    /// Decide a provider (`send:<provider>`) against the declared send rules.
    pub fn send_decision(&self, provider: &str) -> Decision {
        let lower = provider.to_ascii_lowercase();
        let has = |list: &[String]| list.iter().any(|p| p.eq_ignore_ascii_case(&lower));
        if has(&self.never_send) {
            return Decision::Deny;
        }
        if let Some(only) = &self.only_send
            && !has(only)
        {
            return Decision::Deny;
        }
        if has(&self.ask_send) {
            return Decision::Ask;
        }
        if has(&self.held_send) {
            return Decision::Pass;
        }
        Decision::Ask
    }

    /// Whether project content may go to `to`, given `session`'s provider,
    /// `session_allowed` (providers approved for this session or chosen via `/model`),
    /// and whether an `operator` is present (#1118, #1124, #1125).
    pub fn provider_goes(
        &self,
        to: &str,
        session: &str,
        session_allowed: &[String],
        operator: bool,
    ) -> ProviderGoes {
        if to.is_empty() {
            return ProviderGoes::Send;
        }
        match self.send_decision(to) {
            Decision::Deny => ProviderGoes::Refuse,
            Decision::Pass => ProviderGoes::Send,
            Decision::Ask => {
                if to.eq_ignore_ascii_case(session)
                    || session_allowed
                        .iter()
                        .any(|one| one.eq_ignore_ascii_case(to))
                {
                    ProviderGoes::Send
                } else if operator {
                    ProviderGoes::Ask
                } else {
                    ProviderGoes::Refuse
                }
            }
        }
    }

    /// The providers this project's content may go to right now, deduplicated.
    pub fn allowed_providers(&self, session: &str, session_allowed: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut push = |p: &str| {
            let lower = p.to_ascii_lowercase();
            if !lower.is_empty()
                && self.send_decision(&lower) != Decision::Deny
                && !out.contains(&lower)
            {
                out.push(lower);
            }
        };
        push(session);
        for p in session_allowed {
            push(p);
        }
        for p in &self.held_send {
            push(p);
        }
        out
    }

    /// Find the deciding statement source (file + line + table + scope) for
    /// `kinds` with `word` and `by`.
    pub fn source_for(&self, kinds: &[ScopeKind], word: Word, by: By) -> Option<StatementSource> {
        let own = match by {
            By::OwnFile => true,
            By::Project => false,
            By::Rule(_)
            | By::Parent
            | By::Reserved
            | By::Mode(_)
            | By::Answer(_)
            | By::NoOperator
            | By::Nobody => return None,
        };
        let found = self.statements.iter().find(|st| {
            st.own == own
                && st.target.is_none()
                && kinds.contains(&st.kind)
                && st.table.word() == word
        });
        let found = found.or_else(|| {
            // For `web` with `[only]` (target-scoped), match `[only]` on Web.
            self.statements.iter().find(|st| {
                st.own == own
                    && st.table == StatementTable::Only
                    && kinds.contains(&st.kind)
                    && word == Word::No
            })
        });
        found.map(|st| StatementSource {
            file: st.file.clone(),
            line: st.line,
            table: st.table.name().to_owned(),
            scope: st.scope.clone(),
        })
    }
}
