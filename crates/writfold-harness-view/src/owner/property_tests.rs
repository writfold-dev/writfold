//! Property tests checking every invariant and law of `Calculus.Screen`
//! across thousands of reachable traces (#1795).
use super::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn plain(e: Event) -> bool {
    match e {
        Event::Key { key, .. } => key != Key::Toggle,
        Event::Press { .. } | Event::Made { .. } | Event::Wrote { .. } => true,
        Event::Asks { .. } | Event::Back { .. } | Event::Stood { .. } | Event::Gone { .. } => false,
    }
}

fn pick_key(rng: &mut Rng) -> Key {
    match rng.pick(6) {
        0 => Key::Char(97 + rng.pick(3)),
        1 => Key::Erase,
        2 => Key::Enter,
        3 => Key::Down,
        4 => Key::Esc,
        _ => Key::Toggle,
    }
}

fn gen_event(rng: &mut Rng, now: &mut u64, frame: &mut u64, next_id: &mut u64) -> Event {
    let dt = [0, 10, 299, 300, 1000][rng.pick(5) as usize];
    *now = now.saturating_add(dt);
    let t = *now;
    let lag = [0, 50, 300, 1500][rng.pick(4) as usize];
    let came = t.saturating_sub(lag);
    match rng.pick(10) {
        0..=3 => Event::Key {
            key: pick_key(rng),
            came,
            read: t,
        },
        4 => Event::Press { read: t },
        5 => {
            if rng.pick(2) == 0 {
                *next_id += 1;
            }
            Event::Asks {
                id: (*next_id).max(1),
                now: t,
            }
        }
        6 => {
            *frame += 1;
            Event::Made { n: *frame, now: t }
        }
        7 => Event::Wrote {
            n: (*frame).saturating_sub(rng.pick(2)),
            now: t,
        },
        8 if rng.pick(2) == 0 => Event::Back { now: t },
        8 => Event::Stood { now: t },
        _ => Event::Gone { now: t },
    }
}

fn check_box_answer(s: &State, e: Event, s_next: &State, out: Out) -> bool {
    let (Event::Key { key, came, .. }, Out::Box { id, key: k_out }) = (e, out) else {
        return true;
    };
    s.front.is_some_and(|b| {
        b.id == id
            && k_out == key
            && s_next == s
            && b.gave.is_some_and(|g| g <= came)
            && b.said.is_some()
            && !s.list
            && (b.held || s.draft.is_empty())
    })
}

fn check_step_laws(s: &State, e: Event, s_next: &State, out: Out) -> bool {
    if !sound(s_next) || !drawn_inv(s_next) || !check_box_answer(s, e, s_next, out) {
        return false;
    }
    if !matches!(e, Event::Wrote { .. })
        && !(gave_of(s_next).is_none() || gave_of(s_next) == gave_of(s))
    {
        return false;
    }
    if let Event::Key {
        key: Key::Toggle,
        came,
        ..
    } = e
        && matches!(out, Out::Taken | Out::Given)
        && !s
            .front
            .is_some_and(|b| b.shown.is_some_and(|sh| sh <= came))
    {
        return false;
    }
    if let Event::Press { .. } = e
        && !(s_next.list && gave_of(s_next).is_none() && said_of(s_next).is_none())
    {
        return false;
    }
    if let Event::Made { now, .. } = e
        && let Some(b) = s.front
        && said_of(s_next).is_some()
        && !ripe(s, &b, now)
    {
        return false;
    }
    if let Event::Wrote { n, now } = e
        && let Some(b) = s.front
        && b.gave.is_none()
        && let Some(g) = gave_of(s_next)
        && !(g == now && b.said.is_some_and(|m| m <= n))
    {
        return false;
    }
    !(locked(s) && plain(e) && !(locked(s_next) && !matches!(out, Out::Box { .. })))
}

fn check_due_laws(s: &State) -> bool {
    match (s.front, due(s)) {
        (None, d) => d.is_none(),
        (Some(b), Some(d)) => {
            (d == 0 || !ripe(s, &b, d - 1)) && ripe(s, &b, d) && ripe(s, &b, d.saturating_add(500))
        }
        (Some(b), None) => {
            let still =
                !(b.gave.is_none() && b.said.is_none()) || ripe(s, &b, 0) == ripe(s, &b, 10_000);
            still && (!locked(s) || due(s).is_none())
        }
    }
}

#[test]
fn all_laws_hold_over_reachable_traces() {
    let mut rng = Rng(0x1795_cafe_babe_0001);
    for _ in 0..400 {
        let mut s = idle();
        let (mut now, mut frame, mut next_id) = (0, 0, 0);
        assert!(sound(&s) && drawn_inv(&s));
        for _ in 0..40 {
            let e = gen_event(&mut rng, &mut now, &mut frame, &mut next_id);
            let (s_next, out) = step(s.clone(), e);
            assert!(check_step_laws(&s, e, &s_next, out), "law failed on {e:?}");
            assert!(check_due_laws(&s_next), "due law failed after {e:?}");
            s = s_next;
        }
    }
}

#[test]
fn run_append_law_holds_on_split_traces() {
    let mut rng = Rng(0x1795_0002);
    for _ in 0..100 {
        let (mut now, mut frame, mut next_id) = (0, 0, 0);
        let es: Vec<Event> = (0..12)
            .map(|_| gen_event(&mut rng, &mut now, &mut frame, &mut next_id))
            .collect();
        let fs: Vec<Event> = (0..12)
            .map(|_| gen_event(&mut rng, &mut now, &mut frame, &mut next_id))
            .collect();
        let joined: Vec<Event> = es.iter().chain(&fs).copied().collect();
        let (s_all, o_all) = run(idle(), joined);
        let (s1, mut o1) = run(idle(), es);
        let (s2, o2) = run(s1, fs);
        o1.extend(o2);
        assert_eq!((s_all, o_all), (s2, o1));
    }
}
