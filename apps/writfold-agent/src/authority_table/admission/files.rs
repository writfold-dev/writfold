//! Harness-file statement helpers for the authority-table fixture (#1348, #1354).

pub(super) const SCOPES: [&str; 9] = [
    "change", "network", "read", "write", "deliver", "publish", "commit", "web", "report",
];

pub(super) const LISTED: [&str; 5] = [
    "https://listed.example",
    "https://left.example",
    "http://127.0.0.2:8000",
    "https://intra.example",
    "http://169.254.169.254",
];

pub(super) fn off(scopes: &[&str]) -> String {
    let q: Vec<String> = scopes.iter().map(|s| format!("\"{s}\"")).collect();
    format!("[never]\nscopes = [{}]\n", q.join(", "))
}

pub(super) fn web_scopes(origins: &[&str]) -> Vec<String> {
    origins.iter().map(|o| format!("web:{o}")).collect()
}

pub(super) fn table_block(table: &str, items: &[String]) -> String {
    let q: Vec<String> = items.iter().map(|s| format!("\"{s}\"")).collect();
    format!("[{table}]\nscopes = [{}]\n", q.join(", "))
}
