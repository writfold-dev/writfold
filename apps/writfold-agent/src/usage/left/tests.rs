use super::*;
use serde_json::json;

/// Every field this reads, as the schema of codex-cli 0.174.0 names it. The
/// two plan names differ so that each is seen to be read.
fn answers() -> (Value, Value) {
    let account = json!({"requiresOpenaiAuth": true, "account":
        {"type": "chatgpt", "email": "a@example.invalid", "planType": "plus"}});
    let limits = json!({
        "rateLimits": {
            "limitId": "codex",
            "planType": "pro",
            "primary": {"usedPercent": 18, "windowDurationMins": 300, "resetsAt": 1_000},
            "secondary": {"usedPercent": 62, "windowDurationMins": 10_080, "resetsAt": 2_000},
            "credits": {"hasCredits": true, "unlimited": false, "balance": "12.50"}
        },
        "rateLimitsByLimitId": {
            "codex": {"primary": {"usedPercent": 18}},
            "spark": {"limitName": "Spark", "primary": {"usedPercent": 5}}
        },
        "rateLimitResetCredits": {"availableCount": 2, "credits": [
            {"status": "available", "expiresAt": 9_000},
            {"status": "available", "expiresAt": 7_000},
            {"status": "redeemed", "expiresAt": 1}
        ]}
    });
    (account, limits)
}

fn stated(name: &str, used: u32, length: Option<u64>, resets: Option<u64>) -> Window {
    Window {
        name: name.to_owned(),
        length,
        used: Some(used),
        left: None,
        resets: resets.map(Resets::At),
    }
}

fn full() -> Asked {
    Asked {
        plan: Some("pro".to_owned()),
        account: Some(Account("a@example.invalid".to_owned())),
        windows: vec![
            stated("primary", 1_800, Some(18_000), Some(1_000)),
            stated("secondary", 6_200, Some(604_800), Some(2_000)),
        ],
        more: vec![("Spark".to_owned(), stated("primary", 500, None, None))],
        saved: Some(Saved {
            count: 2,
            first_expires: Some(7_000),
        }),
        credits: Some(Credits::Balance("12.50".to_owned())),
    }
}

/// A field of the answers and what reading them without it gives.
type Removal = (&'static str, fn(&mut Asked));

/// Each path is in the account's answer (`a`) or the limits' (`l`).
const REMOVALS: [Removal; 12] = [
    ("a/account/email", |said| said.account = None),
    ("l/rateLimits/planType", |said| {
        said.plan = Some("plus".to_owned())
    }),
    ("l/rateLimits/primary/usedPercent", |said| {
        said.windows[0].used = None
    }),
    ("l/rateLimits/primary/windowDurationMins", |said| {
        said.windows[0].length = None
    }),
    ("l/rateLimits/primary/resetsAt", |said| {
        said.windows[0].resets = None
    }),
    ("l/rateLimits/secondary/usedPercent", |said| {
        said.windows[1].used = None
    }),
    ("l/rateLimits/secondary/windowDurationMins", |said| {
        said.windows[1].length = None
    }),
    ("l/rateLimits/secondary/resetsAt", |said| {
        said.windows[1].resets = None
    }),
    ("l/rateLimits/credits", |said| said.credits = None),
    ("l/rateLimitsByLimitId", |said| said.more.clear()),
    ("l/rateLimitsByLimitId/spark/limitName", |said| {
        said.more[0].0 = "spark".to_owned()
    }),
    ("l/rateLimitResetCredits", |said| said.saved = None),
];

/// Take the field at `path` away, or give it a type it never has.
fn spoil((account, limits): &mut (Value, Value), path: &str, gone: bool) {
    let (which, pointer) = path.split_at(1);
    let value = if which == "a" { account } else { limits };
    let (at, key) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(object) = value.pointer_mut(at).and_then(Value::as_object_mut) {
        match gone {
            true => drop(object.remove(key)),
            false => drop(object.insert(key.to_owned(), json!([true]))),
        }
    }
}

#[test]
fn every_stated_field_is_read() {
    let (account, limits) = answers();
    assert_eq!(read(&account, &limits), full());
}

/// Every one and every two of the fields, missing or mistyped: exactly
/// those parts are absent. A default for a missing `usedPercent` fails here.
#[test]
fn a_missing_or_mistyped_field_removes_its_part_and_nothing_else() {
    for (first, (path, expect)) in REMOVALS.iter().enumerate() {
        for (other, also) in &REMOVALS[first..] {
            for gone in [true, false] {
                // One field inside another that is gone is gone with it.
                if path != other && (other.starts_with(path) || path.starts_with(other)) {
                    continue;
                }
                let mut given = answers();
                spoil(&mut given, path, gone);
                spoil(&mut given, other, gone);
                let mut want = full();
                expect(&mut want);
                if path != other {
                    also(&mut want);
                }
                // A window with nothing stated of it is no window.
                want.windows
                    .retain(|w| w.used.is_some() || w.length.is_some() || w.resets.is_some());
                assert_eq!(read(&given.0, &given.1), want, "{path} and {other}, {gone}");
            }
        }
    }
}

#[test]
fn what_is_not_a_statement_is_not_read() {
    let none = json!({"account": null});
    let limits = json!({"rateLimits": {"planType": "unknown",
        "credits": {"hasCredits": false, "unlimited": false, "balance": "0"}},
        "rateLimitResetCredits": {"availableCount": 0}});
    assert_eq!(read(&none, &limits), Asked::default());
    let unlimited = json!({"rateLimits": {"credits": {"hasCredits": true, "unlimited": true}}});
    assert_eq!(read(&none, &unlimited).credits, Some(Credits::Unlimited));
    // The account's address does not print.
    let said = format!("{:?}", read(&answers().0, &answers().1));
    assert!(!said.contains("example.invalid"), "{said}");
}
