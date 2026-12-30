//! Bounded Kani checks for `writfold-cells` (#1400, #1907): `cut::keep` up to
//! width 16, `row::place` for up to 4 parts and width up to 16, and `sticky`
//! (`resolve`, `prev_prompt`, `next_prompt`, `is_pre_cut`) for up to 4 spans
//! and row coordinates up to 32. "Checked up to this", beside the unbounded
//! Lean proofs in `proofs/cells/`.
#[cfg(kani)]
use crate::cut::{End, keep};
#[cfg(kani)]
use crate::row::{
    Kind, Part, can_give_way, measure, min_width, pick_victim, place, slot_width, step_victim,
};
#[cfg(kani)]
use crate::sticky::{
    MIN_VIEWPORT, STICKY_HEIGHT, Span, is_pre_cut, next_prompt, prev_prompt, resolve,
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

#[cfg(kani)]
fn any_valid_spans() -> ([Span; 4], usize) {
    let len = usize::from(kani::any::<u8>());
    kani::assume(len <= 4);
    let mut buf = [Span { start: 0, end: 1 }; 4];
    let mut prev_end: usize = 0;
    let mut i: usize = 0;
    while i < len {
        let start = usize::from(kani::any::<u8>());
        let end = usize::from(kani::any::<u8>());
        kani::assume(prev_end <= start && start < end && end <= 32);
        buf[i] = Span { start, end };
        prev_end = end;
        i += 1;
    }
    (buf, len)
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn sticky_resolve_bounded() {
    let (buf, len) = any_valid_spans();
    let spans = &buf[..len];
    let top = usize::from(kani::any::<u8>());
    let top2 = usize::from(kani::any::<u8>());
    let vp = usize::from(kani::any::<u8>());
    kani::assume(top <= 32 && top2 <= 32 && top <= top2 && vp <= 32);
    let r = resolve(spans, top, vp);
    assert_eq!(r.sticky_rows + r.body_rows, vp);
    assert_eq!(r.pinned.is_some(), r.sticky_rows == STICKY_HEIGHT);
    assert_eq!(r.pinned.is_none(), r.sticky_rows == 0);
    assert_eq!(r.body_start, top + r.sticky_rows);
    if spans.is_empty() || top == 0 || vp < MIN_VIEWPORT {
        assert!(r.pinned.is_none() && r.sticky_rows == 0);
    }
    if let Some(i) = r.pinned {
        assert!(vp >= MIN_VIEWPORT && r.body_rows >= 6);
        assert!(i < len && spans[i].end <= top);
        assert_eq!(r.scrolled_past, top - spans[i].start);
        assert!(r.scrolled_past >= 1);
        assert!(spans[i].end <= r.body_start);
    }
    let mut j: usize = 0;
    while j < len {
        assert!(r.sticky_rows == 0 || spans[j].end <= top || top + r.sticky_rows <= spans[j].start);
        if let Some(i) = r.pinned {
            if spans[j].end <= top {
                assert!(j <= i);
            }
        }
        if spans[j].start <= top + 1 && top < spans[j].end {
            assert!(r.pinned.is_none());
        }
        j += 1;
    }
    let r2 = resolve(spans, top2, vp);
    if let (Some(i1), Some(i2)) = (r.pinned, r2.pinned) {
        assert!(i1 <= i2);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn sticky_jumps_bounded() {
    let (buf, len) = any_valid_spans();
    let spans = &buf[..len];
    let top = usize::from(kani::any::<u8>());
    let vp = usize::from(kani::any::<u8>());
    kani::assume(top <= 32 && vp <= 32);
    if let Some(s) = prev_prompt(spans, top) {
        assert!(s < top);
        assert!(resolve(spans, s, vp).pinned.is_none());
        let mut i: usize = 0;
        while i < len {
            if spans[i].start < top {
                assert!(spans[i].start <= s);
            }
            i += 1;
        }
    }
    if let Some(s) = next_prompt(spans, top) {
        assert!(s > top);
        assert!(resolve(spans, s, vp).pinned.is_none());
        let mut i: usize = 0;
        while i < len {
            if spans[i].start > top {
                assert!(s <= spans[i].start);
            }
            i += 1;
        }
    }
    if len > 0 {
        let cut = usize::from(kani::any::<u8>());
        kani::assume(cut <= 32);
        assert!(!is_pre_cut(spans[0], None));
        assert_eq!(is_pre_cut(spans[0], Some(cut)), spans[0].end <= cut);
    }
}
