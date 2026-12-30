use super::*;

fn small() -> Limits {
    Limits {
        bytes: 100,
        side: 10,
        pixels: 50,
        store: 150,
        fresh: 2,
        bar: 2,
    }
}

#[test]
fn carry_matches_ground_instances() {
    assert_eq!(carry(For::Turn, Takes::Yes, Standing::Held), Sent::Bytes);
    assert_eq!(
        carry(For::Turn, Takes::Unstated, Standing::Held),
        Sent::Words(Why::Model)
    );
    assert_eq!(
        carry(For::Turn, Takes::No, Standing::Held),
        Sent::Words(Why::Model)
    );
    assert_eq!(
        carry(For::Turn, Takes::Yes, Standing::Left(Why::Refused)),
        Sent::Words(Why::Refused)
    );
    assert_eq!(
        carry(For::Turn, Takes::Yes, Standing::Left(Why::Unknown)),
        Sent::Words(Why::Unknown)
    );
    assert_eq!(
        carry(For::Summary, Takes::Yes, Standing::Held),
        Sent::Words(Why::Summary)
    );
    assert_eq!(
        carry(For::Summary, Takes::Yes, Standing::Left(Why::Room)),
        Sent::Words(Why::Room)
    );
}

#[test]
fn admit_matches_ground_instances() {
    let lim = small();
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((5, 5)), 0, 0, 0),
        Admit::Store
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((5, 5)), 0, 1, 1),
        Admit::Store
    );
    assert_eq!(
        admit(lim, Takes::Unstated, Kind::Png, 10, Some((2, 2)), 0, 0, 0),
        Admit::PathOnly
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Other, 10, Some((2, 2)), 0, 0, 0),
        Admit::PathOnly
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((2, 2)), 0, 0, 2),
        Admit::Refuse(Refused::Barred)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 101, Some((2, 2)), 0, 0, 0),
        Admit::Refuse(Refused::Large)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, None, 0, 0, 0),
        Admit::Refuse(Refused::Unread)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((0, 5)), 0, 0, 0),
        Admit::Refuse(Refused::Unread)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((10, 10)), 0, 0, 0),
        Admit::Refuse(Refused::Wide)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((11, 2)), 0, 0, 0),
        Admit::Refuse(Refused::Wide)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 10, Some((2, 2)), 0, 2, 0),
        Admit::Refuse(Refused::Crowded)
    );
    assert_eq!(
        admit(lim, Takes::Yes, Kind::Png, 60, Some((2, 2)), 100, 0, 0),
        Admit::Refuse(Refused::Full)
    );
}

#[test]
fn admit_handles_u64_max_without_overflow() {
    let huge = Limits {
        bytes: u64::MAX,
        side: u64::MAX,
        pixels: u64::MAX,
        store: u64::MAX,
        fresh: 4,
        bar: 2,
    };
    assert_eq!(
        admit(
            huge,
            Takes::Yes,
            Kind::Png,
            10,
            Some((u64::MAX, 2)),
            0,
            0,
            0
        ),
        Admit::Refuse(Refused::Wide)
    );
    assert_eq!(
        admit(
            huge,
            Takes::Yes,
            Kind::Png,
            10,
            Some((2, 2)),
            u64::MAX,
            0,
            0
        ),
        Admit::Refuse(Refused::Full)
    );
}

#[test]
fn after_again_and_resumed_match_ground_instances() {
    assert_eq!(after(false, Fault::Refused), Next::Leave);
    assert_eq!(after(false, Fault::Other), Next::Leave);
    assert_eq!(after(true, Fault::Refused), Next::Stay);
    assert_eq!(after(false, Fault::Unsent), Next::Stay);
    assert_eq!(after(false, Fault::Unjudged), Next::Stay);
    assert_eq!(after(false, Fault::Stopped), Next::Stay);

    assert!(again(Fault::Refused, 1));
    assert!(!again(Fault::Refused, 0));
    assert!(!again(Fault::Other, 3));
    assert!(!again(Fault::Unjudged, 3));
    assert!(!again(Fault::Unsent, 3));
    assert!(!again(Fault::Stopped, 3));

    assert_eq!(resumed(false, true, false), Next::Leave);
    assert_eq!(resumed(false, true, true), Next::Stay);
    assert_eq!(resumed(false, false, false), Next::Stay);
    assert_eq!(resumed(true, true, false), Next::Stay);
}

#[test]
fn shed_and_size_match_ground_instances() {
    assert_eq!(shed(8, 4, 8), 0);
    assert_eq!(shed(8, 4, 9), 5);
    assert_eq!(shed(8, 4, 12), 8);
    assert_eq!(shed(4, 8, 5), 0);

    assert_eq!(size(10, &[]), 10);
    assert_eq!(
        size(
            10,
            &[Pic {
                tokens: 7,
                held: true
            }]
        ),
        38
    );
    assert_eq!(
        size(
            10,
            &[Pic {
                tokens: 7,
                held: false
            }]
        ),
        10
    );
    assert_eq!(
        size(
            u64::MAX,
            &[Pic {
                tokens: 1,
                held: true
            }]
        ),
        u64::MAX
    );
    assert_eq!(
        size(
            10,
            &[Pic {
                tokens: u64::MAX,
                held: true
            }]
        ),
        u64::MAX
    );
}
