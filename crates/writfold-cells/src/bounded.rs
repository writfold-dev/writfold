//! Bounded Kani checks for `writfold-cells` (#1400): `cut::keep` up to width 16
//! and `row::place` for up to 4 parts and width up to 16. "Checked up to this",
//! beside the unbounded Lean proofs in `proofs/cells/`.
#[cfg(kani)]
use crate::cut::{End, keep};
#[cfg(kani)]
use crate::row::{
    Kind, Part, can_give_way, measure, min_width, pick_victim, place, slot_width, step_victim,
};

#[cfg(kani)]
fn any_kind() -> Kind {
    match kani::any::<u8>() % 3 {
        0 => Kind::Fixed,
        1 => Kind::Grows,
        _ => Kind::Yields,
    }
}

#[cfg(kani)]
fn any_part() -> Part {
    let want = usize::from(kani::any::<u8>());
    let least = usize::from(kani::any::<u8>());
    let reserve = usize::from(kani::any::<u8>());
    let gap = usize::from(kani::any::<u8>());
    kani::assume(want <= 16 && least <= 16 && reserve <= 16 && gap <= 4);
    let rank: u8 = kani::any::<u8>() % 4;
    let stays: bool = kani::any();
    Part {
        want,
        least,
        reserve,
        gap,
        kind: any_kind(),
        rank,
        stays,
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn cut_keep_bounded() {
    let len = usize::from(kani::any::<u8>());
    kani::assume(len <= 4);
    let mut buf = [0usize; 4];
    let mut i = 0;
    while i < len {
        let w = usize::from(kani::any::<u8>());
        kani::assume(w <= 8);
        buf[i] = w;
        i += 1;
    }
    let widths = &buf[..len];
    let room = usize::from(kani::any::<u8>());
    let mark = usize::from(kani::any::<u8>());
    kani::assume(room <= 16 && mark <= 4);
    let end = if kani::any::<bool>() {
        End::Back
    } else {
        End::Front
    };
    let res = keep(widths, room, mark, end);
    assert!(res.count <= len);
    let mut total: usize = 0;
    let mut k = 0;
    while k < len {
        total += widths[k];
        k += 1;
    }
    if total <= room {
        assert_eq!(res.count, len);
        assert!(!res.marked);
    }
    let mut kept: usize = 0;
    let mut j = 0;
    while j < res.count {
        let idx = match end {
            End::Back => j,
            End::Front => len - 1 - j,
        };
        kept += widths[idx];
        j += 1;
    }
    let used = kept + if res.marked { mark } else { 0 };
    assert!(used <= room);
    if res.marked && res.count < len {
        let next = match end {
            End::Back => widths[res.count],
            End::Front => widths[len - 1 - res.count],
        };
        assert!(kept + next + mark > room);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn row_step_bounded() {
    let len = usize::from(kani::any::<u8>());
    kani::assume(len <= 4);
    let width = usize::from(kani::any::<u8>());
    kani::assume(width <= 16);
    let mut parts = [Part {
        want: 0,
        least: 0,
        reserve: 0,
        gap: 0,
        kind: Kind::Fixed,
        rank: 0,
        stays: false,
    }; 4];
    let mut widths = [None; 4];
    let mut i = 0;
    while i < len {
        let p = any_part();
        let slot = slot_width(&p);
        let min = min_width(&p);
        assert!(min <= slot);
        parts[i] = p;
        widths[i] = if kani::any::<bool>() {
            let w = usize::from(kani::any::<u8>());
            kani::assume(w <= slot);
            Some(w)
        } else {
            None
        };
        i += 1;
    }
    let ps = &parts[..len];
    let ws = &widths[..len];
    if let Some(used) = measure(width, ps, ws) {
        assert!(used <= width);
    }
    if let Some(v) = pick_victim(ps, ws) {
        assert!(v < len);
        assert!(can_give_way(&ps[v], ws[v]));
        let mut k = 0;
        while k < len {
            if can_give_way(&ps[k], ws[k]) {
                assert!(ps[v].rank <= ps[k].rank);
            }
            k += 1;
        }
        let next = step_victim(width, ps, ws, v);
        assert_eq!(next.len(), len);
        match (ws[v], next[v]) {
            (Some(old), Some(nw)) => assert!(nw < old),
            (Some(_), None) => assert!(!ps[v].stays),
            _ => assert!(false),
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn row_place_one_bounded() {
    let width = usize::from(kani::any::<u8>());
    kani::assume(width <= 16);
    let p = any_part();
    let spans = place(width, &[p]);
    assert_eq!(spans.len(), 1);
    if let Some(span) = spans[0] {
        assert!(span.start <= width);
        assert!(span.width <= width - span.start);
    }
}
