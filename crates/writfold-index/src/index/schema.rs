//! The derived index schema. No derived table holds a clock value or an
//! auto-assigned row ID, so equal inputs give equal rows.
//!
//! Phase A tables (`files`, `claims`, `claim_aliases`, `sections`, `heads`,
//! `citations`, `refs`, `mentions`, `fts`, `tri`) are a pure function of one file and are
//! replaced per file on refresh. Phase B tables (`records`, `aliases`,
//! `dups`, `forms`, `edges`) are a pure function of all Phase A rows and are
//! recomputed in full whenever any file changed. `words` is a function of
//! `forms` and `heads` ([`super::forms`]). `meta` and `cite_checks`
//! are outside the equality claim, and so are the row numbers of `names`, an access path
//! that records the full-text row of each file so a refresh deletes it by
//! row ID (an FTS5 delete by an unindexed column scans the whole table).
//! `mentions` names a file by that number, and is compared by the path
//! the number stands for.

/// Bumped when the schema changes; a different stored value rebuilds.
pub const SCHEMA: &str = "12";
/// Bumped when derivation changes; a different stored value rebuilds.
pub const EXTRACTOR: &str = "writfold-kb-extract/4";

/// Every table without secondary indexes, so a fresh build can populate
/// rows first and bulk-create secondary indexes in sorted order (#945).
const TABLES: &str = "
PRAGMA user_version = 12;
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE files(path TEXT PRIMARY KEY, sha256 BLOB NOT NULL, size INTEGER NOT NULL,
                   kind TEXT NOT NULL, parse_status TEXT NOT NULL, parse_error TEXT,
                   heading TEXT);
CREATE TABLE run_sidecars(path TEXT PRIMARY KEY, state TEXT, unreadable INTEGER NOT NULL);
CREATE TABLE claims(path TEXT PRIMARY KEY, id TEXT NOT NULL, kind TEXT NOT NULL,
                    line INTEGER NOT NULL, title TEXT, status TEXT, project TEXT,
                    created TEXT, updated TEXT, summary TEXT, extra TEXT NOT NULL);
CREATE TABLE claim_aliases(path TEXT NOT NULL, alias TEXT NOT NULL, source TEXT NOT NULL,
                           PRIMARY KEY(path, alias, source));
CREATE TABLE records(id TEXT PRIMARY KEY, kind TEXT NOT NULL, path TEXT NOT NULL,
                     line INTEGER NOT NULL, title TEXT, status TEXT, project TEXT,
                     created TEXT, updated TEXT, summary TEXT, extra TEXT NOT NULL);
CREATE TABLE aliases(alias TEXT NOT NULL, record_id TEXT NOT NULL, source TEXT NOT NULL,
                     PRIMARY KEY(alias, record_id, source)) WITHOUT ROWID;
CREATE TABLE dups(path TEXT PRIMARY KEY, id TEXT NOT NULL);
CREATE TABLE sections(path TEXT NOT NULL, ord INTEGER NOT NULL, name TEXT NOT NULL,
                      line_first INTEGER NOT NULL, line_last INTEGER NOT NULL,
                      PRIMARY KEY(path, ord));
-- The names `find` compares a question with, in the form it compares
-- them in (`writfold_core::find::norm`), so that a question reads the
-- names it could match and normalizes none (#1242). `forms`: a record's
-- ID, its ID after the typed prefix, its last segment and its title
-- (ranks 0 to 3) and its aliases (4). `heads`: a section's name. `words`:
-- each part of each form of the two.
CREATE TABLE forms(norm TEXT NOT NULL, rank INTEGER NOT NULL, id TEXT NOT NULL,
                   form TEXT NOT NULL, PRIMARY KEY(norm, rank, id, form)) WITHOUT ROWID;
CREATE TABLE heads(norm TEXT NOT NULL, path TEXT NOT NULL, ord INTEGER NOT NULL,
                   PRIMARY KEY(norm, path, ord)) WITHOUT ROWID;
CREATE TABLE words(word TEXT NOT NULL, norm TEXT NOT NULL,
                   PRIMARY KEY(word, norm)) WITHOUT ROWID;
CREATE TABLE citations(path TEXT NOT NULL, ord INTEGER NOT NULL, line INTEGER NOT NULL,
                       kind TEXT, repo TEXT, rev TEXT, cpath TEXT, l_first INTEGER, l_last INTEGER,
                       blob TEXT, span TEXT, seen TEXT, ttl TEXT, state TEXT, marked TEXT,
                       illustrative INTEGER NOT NULL, complete INTEGER NOT NULL,
                       malformed TEXT, fields TEXT NOT NULL, raw TEXT NOT NULL,
                       PRIMARY KEY(path, ord));
-- What an author wrote: fields, links and citations.
CREATE TABLE refs(path TEXT NOT NULL, line INTEGER NOT NULL, ord INTEGER NOT NULL,
                  src TEXT NOT NULL, rel TEXT NOT NULL, token TEXT NOT NULL,
                  origin TEXT NOT NULL, status TEXT NOT NULL, cite_ord INTEGER,
                  PRIMARY KEY(path, ord));
CREATE TABLE edges(src TEXT NOT NULL, rel TEXT NOT NULL, dst TEXT NOT NULL,
                   origin TEXT NOT NULL, status TEXT NOT NULL,
                   prov_path TEXT NOT NULL, prov_line INTEGER NOT NULL, cite_ord INTEGER,
                   PRIMARY KEY(src, rel, dst, origin, prov_path, prov_line)) WITHOUT ROWID;
-- Every token of a file's prose that could be a record's ID
-- (`parse::mention`), once for a file, with the line it first stands on
-- (#1364). Nine in ten name nothing, so a candidate is no row of `refs`:
-- it is its token, its file and its line, found by the token when a key
-- appears or goes. `file` is the file's row in `names`, which a file
-- keeps for as long as it has one (`build::Text::insert_at`). The edge a
-- candidate gives is the edge a row of `refs` with the relation
-- `mentions`, the origin `mention` and the status `inferred` gave.
CREATE TABLE mentions(token TEXT NOT NULL, file INTEGER NOT NULL, line INTEGER NOT NULL,
                      PRIMARY KEY(token, file)) WITHOUT ROWID;
-- Commit-seal line provenance records and hunks (`writfold-provenance/1`, #1405).
CREATE TABLE provenance_records(path TEXT PRIMARY KEY, commit_sha TEXT NOT NULL,
                                repo TEXT, run_id TEXT, step_id TEXT, session_id TEXT,
                                stands_for TEXT, truncated INTEGER NOT NULL);
CREATE TABLE provenance_hunks(path TEXT NOT NULL, ord INTEGER NOT NULL,
                              commit_sha TEXT NOT NULL, file_path TEXT NOT NULL,
                              start_line INTEGER NOT NULL, end_line INTEGER NOT NULL,
                              digest TEXT NOT NULL, attribution TEXT NOT NULL,
                              calls TEXT NOT NULL, note TEXT,
                              PRIMARY KEY(path, ord));
";

/// Secondary indexes read during Phase B (`claims_id`, `records_path`).
pub(super) const INDEXES_PHASE_B: &str = "
CREATE INDEX claims_id ON claims(id, path);
CREATE INDEX records_path ON records(path);
";

/// Secondary indexes built after Phase B so fresh builds bulk-sort them
/// instead of maintaining every B-tree row-by-row during Phase A (#945).
pub(super) const INDEXES_POST: &str = "
-- Checked-token fallback visits matching occurrences in preference order (#422).
CREATE INDEX citations_raw ON citations(raw, path, ord);
-- Incoming edges in key order, so a page of a hub's referrers reads only
-- that page (#60).
CREATE INDEX edges_dst ON edges(dst, src, rel, origin, prov_path, prov_line);
-- A refresh replaces the edges of the files whose references changed (#59).
CREATE INDEX edges_prov ON edges(prov_path);
-- A key change finds the files whose tokens now resolve differently (#65).
CREATE INDEX refs_token ON refs(token);
-- What `index status` reads to count the unresolved references (#1259).
CREATE INDEX refs_authored ON refs(path, line, src, rel, origin);
-- A file's candidates: a refresh replaces them where they differ, and
-- the edges of one file are made from them. It holds the whole row.
CREATE INDEX mentions_file ON mentions(file, line);
CREATE INDEX provenance_records_commit ON provenance_records(commit_sha, path);
CREATE INDEX provenance_hunks_commit_file ON provenance_hunks(commit_sha, file_path, start_line, end_line);
CREATE INDEX provenance_hunks_digest ON provenance_hunks(digest, file_path);
";

/// The full-text tables, as a rebuild and the live index hold them.
const FULL_TEXT: &str = "
CREATE VIRTUAL TABLE fts USING fts5(id, title, summary, body, path UNINDEXED,
                                    tokenize = 'porter unicode61 remove_diacritics 2');
-- Which trigrams a file holds, and nothing else: no text of its own
-- (#1235). The words are index::grams', and a row is removed by giving FTS5
-- the same words again (build::delete_file), so `grams` is part of the
-- format. Not `contentless_delete`: under it the bundled SQLite leaves a
-- removed row in the totals record.
CREATE VIRTUAL TABLE tri USING fts5(grams, tokenize = 'ascii', detail = none, content = '');
";

/// The word table with nothing tokenized, and no trigram table, for
/// `index check` (#1209).
const PLAIN_TEXT: &str = "
CREATE TABLE fts(id, title, summary, body, path);
";

const ACCESS: &str = "
-- The ID, title and path of each full-text row, read without its body, and
-- the row of each path.
CREATE TABLE names(row INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, id TEXT NOT NULL,
                   title TEXT);
CREATE TABLE cite_checks(path TEXT NOT NULL, ord INTEGER NOT NULL, repo_head TEXT NOT NULL,
                         verdict TEXT NOT NULL, new_first INTEGER, new_last INTEGER,
                         new_path TEXT, detail TEXT, checked_at TEXT NOT NULL,
                         PRIMARY KEY(path, ord));
";

/// `meta` keys, outside the equality claim: the pin at the last build from
/// nothing or the last verify that found the index equal, the files
/// refreshes have re-derived since, and the whole pin that count holds for.
/// An older version refreshes the same index and leaves all three alone.
pub const TRI_EQUAL: &str = "tri_equal";
pub const TRI_SINCE: &str = "tri_since";
pub const TRI_AT: &str = "tri_at";

/// The schema, with full-text indexes or with plain tables in their place.
pub fn ddl(full_text: bool) -> String {
    let text = if full_text { FULL_TEXT } else { PLAIN_TEXT };
    [TABLES, INDEXES_PHASE_B, INDEXES_POST, text, ACCESS].concat()
}

/// The tables without secondary indexes, for bulk population in [`super::build::build`].
pub(super) fn ddl_tables(full_text: bool) -> String {
    let text = if full_text { FULL_TEXT } else { PLAIN_TEXT };
    [TABLES, text, ACCESS].concat()
}

/// Phase A rows of one file, deleted before it is re-derived, after its row
/// of `tri`; those of `refs` are written where they differ
/// ([`super::refs::replace`]).
pub const DELETE_FILE: [&str; 10] = [
    "DELETE FROM fts WHERE rowid = (SELECT row FROM names WHERE path = ?1)",
    "DELETE FROM names WHERE path = ?1",
    "DELETE FROM files WHERE path = ?1",
    "DELETE FROM run_sidecars WHERE path = ?1",
    "DELETE FROM provenance_records WHERE path = ?1",
    "DELETE FROM provenance_hunks WHERE path = ?1",
    "DELETE FROM claims WHERE path = ?1",
    "DELETE FROM claim_aliases WHERE path = ?1",
    "DELETE FROM sections WHERE path = ?1",
    "DELETE FROM citations WHERE path = ?1",
];

/// Phase B, before project synthesis: each claimed ID goes to the first
/// claiming file in path order; later claimants are duplicates (counted as
/// unreadable). Aliases come from the winning claims.
pub const PHASE_B_RECORDS: &str = "
DELETE FROM records; DELETE FROM aliases; DELETE FROM dups;
INSERT INTO records SELECT id, kind, path, line, title, status, project, created, updated, summary, extra
  FROM claims c WHERE c.path = (SELECT min(path) FROM claims WHERE id = c.id);
INSERT INTO dups SELECT path, id FROM claims c
  WHERE c.path <> (SELECT min(path) FROM claims WHERE id = c.id);
INSERT OR IGNORE INTO aliases SELECT a.alias, c.id, a.source
  FROM claim_aliases a JOIN claims c ON c.path = a.path
  WHERE a.path NOT IN (SELECT path FROM dups);
";

/// Phase B, the edges of what an author wrote ([`MENTION_EDGES`] for the
/// candidates): a token resolves to a record ID exactly; else through an
/// alias that names one record only; `path:<file>` names the records of a
/// file; `code:`, `commit:` and `pr:` tokens are nodes outside the KB, and so are the
/// `kind:`, `relation:` and `lifecycle:` tokens of a `kind=vocab` citation (#306). A
/// mention of the file's own record is not an edge. Rows are inserted in
/// key order, so which duplicate provenance wins does not depend on the
/// order files were indexed in.
pub const PHASE_B_EDGES: [&str; 4] = [
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, rec.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM refs r JOIN records rec ON rec.id = r.token
  WHERE r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord, rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, a.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM refs r
  JOIN (SELECT alias, min(record_id) AS id FROM aliases GROUP BY alias
        HAVING COUNT(DISTINCT record_id) = 1) a ON a.alias = r.token
  WHERE r.path NOT IN (SELECT path FROM dups)
    AND NOT EXISTS (SELECT 1 FROM records WHERE id = r.token)
  ORDER BY r.path, r.ord",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, rec.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM refs r JOIN records rec ON rec.path = substr(r.token, 6)
  WHERE r.token GLOB 'path:*' AND r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord, rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, r.token, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM refs r
  WHERE (r.token GLOB 'code:*' OR r.token GLOB 'commit:*' OR r.token GLOB 'pr:*'
         OR (r.origin = 'cite' AND (r.token GLOB 'kind:*' OR r.token GLOB 'relation:*' OR r.token GLOB 'lifecycle:*')))
    AND r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord",
];

/// Phase B, the edges of the candidates: a token that is a record's ID,
/// or an alias that names one record only, is a `mentions` edge from the
/// file's record (`names.id`: the record the file claims, or `doc:<path>`)
/// at the token's line, unless it names that record itself.
///
/// A candidate is letters, digits and `_ . / -`, with one of
/// `parse::mention`'s typed prefixes or none, so it never has a prefix
/// that names a file or a node outside the KB: the third and fourth of
/// [`PHASE_B_EDGES`] have nothing to read here.
///
/// The joins are in the order they are written in (`CROSS JOIN`): from
/// the keys to the candidates that name them, or from the affected files
/// to their candidates, and never through every candidate.
///
/// No order is asked for. An edge's key holds its file and its line, and
/// what a candidate's edge holds besides the key is the same for every
/// candidate, so two candidates of a file that reach one record on one
/// line give one and the same row, whichever comes first.
pub const MENTION_EDGES: [&str; 2] = [
    "INSERT OR IGNORE INTO edges
  SELECT n.id, 'mentions', rec.id, 'mention', 'inferred', n.path, m.line, NULL
  FROM records rec CROSS JOIN mentions m ON m.token = rec.id
  CROSS JOIN names n ON n.row = m.file
  WHERE n.path NOT IN (SELECT path FROM dups) AND n.id <> rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT n.id, 'mentions', a.id, 'mention', 'inferred', n.path, m.line, NULL
  FROM (SELECT alias, min(record_id) AS id FROM aliases GROUP BY alias
        HAVING COUNT(DISTINCT record_id) = 1) a
  CROSS JOIN mentions m ON m.token = a.alias CROSS JOIN names n ON n.row = m.file
  WHERE n.path NOT IN (SELECT path FROM dups)
    AND NOT EXISTS (SELECT 1 FROM records WHERE id = m.token) AND n.id <> a.id",
];

/// [`MENTION_EDGES`] restricted to the files in `temp.affected`, read
/// through `mentions_file`.
pub const MENTION_EDGES_OF: [&str; 2] = [
    "INSERT OR IGNORE INTO edges
  SELECT n.id, 'mentions', rec.id, 'mention', 'inferred', n.path, m.line, NULL
  FROM temp.affected f CROSS JOIN names n ON n.path = f.path
  CROSS JOIN mentions m INDEXED BY mentions_file ON m.file = n.row
  CROSS JOIN records rec ON rec.id = m.token
  WHERE n.path NOT IN (SELECT path FROM dups) AND n.id <> rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT n.id, 'mentions', a.id, 'mention', 'inferred', n.path, m.line, NULL
  FROM temp.affected f CROSS JOIN names n ON n.path = f.path
  CROSS JOIN mentions m INDEXED BY mentions_file ON m.file = n.row
  CROSS JOIN (SELECT alias, min(record_id) AS id FROM aliases GROUP BY alias
        HAVING COUNT(DISTINCT record_id) = 1) a ON a.alias = m.token
  WHERE n.path NOT IN (SELECT path FROM dups)
    AND NOT EXISTS (SELECT 1 FROM records WHERE id = m.token) AND n.id <> a.id",
];

/// The rows of `refs`, among the files in `temp.affected`, that any of
/// [`PHASE_B_EDGES`] could turn into an edge: a token that is a record ID or
/// an alias, or has one of the prefixes: four statements would each read
/// all of a file's rows.
pub const EDGE_CANDIDATES: &str = "
CREATE TEMP TABLE IF NOT EXISTS candidates(path TEXT, line INTEGER, ord INTEGER, src TEXT,
  rel TEXT, token TEXT, origin TEXT, status TEXT, cite_ord INTEGER);
DELETE FROM temp.candidates;
INSERT INTO temp.candidates
  SELECT r.path, r.line, r.ord, r.src, r.rel, r.token, r.origin, r.status, r.cite_ord
  FROM main.refs r
  WHERE r.path IN (SELECT path FROM temp.affected)
    AND (r.token GLOB 'path:*' OR r.token GLOB 'code:*' OR r.token GLOB 'commit:*'
         OR r.token GLOB 'pr:*' OR r.token GLOB 'kind:*' OR r.token GLOB 'relation:*'
         OR r.token GLOB 'lifecycle:*'
         OR EXISTS (SELECT 1 FROM records WHERE id = r.token)
         OR r.token IN (SELECT alias FROM aliases));
";

/// [`PHASE_B_EDGES`] restricted to the files in `temp.affected`: their
/// edges only (#59), read from [`EDGE_CANDIDATES`]. Edges partition by
/// `prov_path`, so the other files' edges are untouched and every conflict
/// stays within one file.
pub const PHASE_B_EDGES_OF: [&str; 4] = [
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, rec.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM temp.candidates r JOIN records rec ON rec.id = r.token
  WHERE r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord, rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, a.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM temp.candidates r
  JOIN (SELECT alias, min(record_id) AS id FROM aliases GROUP BY alias
        HAVING COUNT(DISTINCT record_id) = 1) a ON a.alias = r.token
  WHERE r.path NOT IN (SELECT path FROM dups)
    AND NOT EXISTS (SELECT 1 FROM records WHERE id = r.token)
  ORDER BY r.path, r.ord",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, rec.id, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM temp.candidates r JOIN records rec ON rec.path = substr(r.token, 6)
  WHERE r.token GLOB 'path:*' AND r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord, rec.id",
    "INSERT OR IGNORE INTO edges
  SELECT r.src, r.rel, r.token, r.origin, r.status, r.path, r.line, r.cite_ord
  FROM temp.candidates r
  WHERE (r.token GLOB 'code:*' OR r.token GLOB 'commit:*' OR r.token GLOB 'pr:*'
         OR (r.origin = 'cite' AND (r.token GLOB 'kind:*' OR r.token GLOB 'relation:*' OR r.token GLOB 'lifecycle:*')))
    AND r.path NOT IN (SELECT path FROM dups)
  ORDER BY r.path, r.ord",
];

/// Every derived table in canonical order, as `(name, select, key
/// columns)`: the index equals a rebuild when these selects return equal
/// rows. The key columns name a row in a mismatch report.
pub const CANONICAL: [(&str, &str, usize); 19] = [
    ("files", "SELECT * FROM files ORDER BY path", 1),
    (
        "run_sidecars",
        "SELECT * FROM run_sidecars ORDER BY path",
        1,
    ),
    (
        "provenance_records",
        "SELECT * FROM provenance_records ORDER BY path",
        1,
    ),
    (
        "provenance_hunks",
        "SELECT * FROM provenance_hunks ORDER BY path, ord",
        2,
    ),
    ("claims", "SELECT * FROM claims ORDER BY path", 1),
    (
        "claim_aliases",
        "SELECT * FROM claim_aliases ORDER BY path, alias, source",
        3,
    ),
    ("records", "SELECT * FROM records ORDER BY id", 1),
    (
        "aliases",
        "SELECT * FROM aliases ORDER BY alias, record_id, source",
        3,
    ),
    ("dups", "SELECT * FROM dups ORDER BY path", 1),
    ("sections", "SELECT * FROM sections ORDER BY path, ord", 2),
    (
        "forms",
        "SELECT * FROM forms ORDER BY norm, rank, id, form",
        4,
    ),
    ("heads", "SELECT * FROM heads ORDER BY norm, path, ord", 3),
    ("words", "SELECT * FROM words ORDER BY word, norm", 2),
    ("citations", "SELECT * FROM citations ORDER BY path, ord", 2),
    ("refs", "SELECT * FROM refs ORDER BY path, ord", 3),
    // By the path its file's number stands for. A candidate whose number
    // no file has is a row without a path, which no rebuild has.
    (
        "mentions",
        "SELECT n.path, m.token, m.line FROM mentions m LEFT JOIN names n ON n.row = m.file \
         ORDER BY n.path, m.token",
        2,
    ),
    (
        "edges",
        "SELECT * FROM edges ORDER BY src, rel, dst, origin, prov_path, prov_line",
        6,
    ),
    (
        "fts",
        "SELECT path, id, title, summary, body FROM fts ORDER BY path, id",
        2,
    ),
    (
        "names",
        "SELECT path, id, title FROM names ORDER BY path, id",
        2,
    ),
];
