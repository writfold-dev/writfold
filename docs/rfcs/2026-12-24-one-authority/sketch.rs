// Throwaway sketch: do the types of the one-authority design work, and do the laws hold on a small universe?
#![allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act { Read, Write, Run, Reach, Fetch, Send, Commit, Push, Publish, Deliver, Gate, Plan, Spawn }
const ACTS: [Act; 13] = [Act::Read, Act::Write, Act::Run, Act::Reach, Act::Fetch, Act::Send, Act::Commit, Act::Push, Act::Publish, Act::Deliver, Act::Gate, Act::Plan, Act::Spawn];
/// What a command with no sandbox can do and a sandbox prevents. Not here: Fetch and Send (the host's own acts) and
/// the acts only the engine performs (Kb, Skill, Spawn, Mail, Ask, Report).
const IMPLIED_ACTS: [Act; 9] = [Act::Read, Act::Write, Act::Reach, Act::Commit, Act::Push, Act::Publish, Act::Deliver, Act::Gate, Act::Plan];
/// Never Reserved: a free command is the operator's own shell and git writes .git; `reserved()` speaks of
/// Writfold's own writers. Were it implied, no command would ever run free.
const IMPLIED_ATS: [At; 3] = [At::Tree, At::Beyond, At::Guarded];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At { Tree, Reserved, Beyond, Guarded }
const ATS: [At; 4] = [At::Tree, At::Reserved, At::Beyond, At::Guarded];
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Far { Within, Change, Commit, Beyond, Guarded, Reserved }
fn far(act: Act, at: At) -> Far {
    match (act, at) {
        (Act::Read, At::Tree | At::Reserved) => Far::Within,
        (Act::Write | Act::Run, At::Reserved) => Far::Reserved,
        (_, At::Guarded) => Far::Guarded,
        (Act::Publish | Act::Push | Act::Reach | Act::Fetch | Act::Send | Act::Deliver, _) => Far::Beyond,
        (_, At::Beyond) => Far::Beyond,
        (Act::Commit, _) => Far::Commit,
        (Act::Write, At::Tree) => Far::Change,
        (Act::Run | Act::Spawn | Act::Gate | Act::Plan, At::Tree) => Far::Within,
        (_, At::Reserved) => Far::Within,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Effect { act: Act, at: At, name: Vec<u64>, call: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mode { Confirm, Auto, Flow, Open }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By { Rule(u64), OwnFile, Project, Parent, Reserved, Mode(Mode), Answer(u64), NoOperator, Nobody }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word { No, Ask, Hold }
#[derive(Clone, Debug, PartialEq, Eq)]
enum Name { Any, Under(Vec<u64>), But(Vec<Vec<u64>>) }
/// `call`: when some, only effects of that call.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Scope { act: Option<Act>, lo: Far, hi: Far, name: Name, call: Option<u64> }
mod said {
    use super::*;
    /// Fields private: only the constructors below make one.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Said { word: Word, by: By, scope: Scope }
    impl Said {
        pub fn word(&self) -> Word { self.word }
        pub fn by(&self) -> By { self.by }
        pub fn scope(&self) -> &Scope { &self.scope }
    }
    fn clip(mut scope: Scope, most: Far) -> Scope { if scope.hi > most { scope.hi = most; } scope }
    /// The operator's own file: any word; a Hold never reaches a Guarded effect.
    pub fn own_file(word: Word, scope: Scope) -> Said {
        let scope = if word == Word::Hold { clip(scope, Far::Beyond) } else { scope };
        Said { word, by: By::OwnFile, scope }
    }
    /// A project's file: it cannot hold.
    pub fn project(word: Word, scope: Scope) -> Option<Said> {
        match word { Word::Hold => None, Word::No | Word::Ask => Some(Said { word, by: By::Project, scope }) }
    }
    pub fn rule(id: u64, deny: bool, call: u64) -> Said {
        let all = Scope { act: None, lo: Far::Within, hi: Far::Reserved, name: Name::Any, call: Some(call) };
        Said { word: if deny { Word::No } else { Word::Ask }, by: By::Rule(id), scope: all }
    }
    pub fn reserved() -> Said {
        Said { word: Word::No, by: By::Reserved, scope: Scope { act: None, lo: Far::Reserved, hi: Far::Reserved, name: Name::Any, call: None } }
    }
    pub fn mode(m: Mode) -> Vec<Said> {
        let hold = |hi| Said { word: Word::Hold, by: By::Mode(m), scope: Scope { act: None, lo: Far::Within, hi, name: Name::Any, call: None } };
        match m {
            // Confirm asks before every change: on the rungs Change and Commit, and before a write beyond the
            // tree, which a file's hold on folders would otherwise pass.
            Mode::Confirm => vec![
                hold(Far::Within),
                Said { word: Word::Ask, by: By::Mode(m), scope: Scope { act: None, lo: Far::Change, hi: Far::Commit, name: Name::Any, call: None } },
                Said { word: Word::Ask, by: By::Mode(m), scope: Scope { act: Some(Act::Write), lo: Far::Beyond, hi: Far::Beyond, name: Name::Any, call: None } },
            ],
            Mode::Auto => vec![hold(Far::Change)],
            Mode::Flow => vec![hold(Far::Commit)],
            Mode::Open => vec![hold(Far::Guarded)],
        }
    }
    /// The operator's yes to a question about `effect`. It never covers another act or another rung.
    /// `wide` none: this very call, and only what was asked (the effect's name and what lies under it).
    /// `wide` n: for the session, the first n components of the name (none of them: any name); never for a
    /// Guarded effect.
    pub fn answer(request: u64, effect: &Effect, wide: Option<usize>) -> Option<Said> {
        let far = far(effect.act, effect.at);
        let named = |words: &[u64]| if words.is_empty() { Name::Any } else { Name::Under(words.to_vec()) };
        let scope = match wide {
            None => Scope { act: Some(effect.act), lo: far, hi: far, name: named(&effect.name), call: Some(effect.call) },
            Some(_) if far > Far::Beyond => return None,
            Some(n) => Scope { act: Some(effect.act), lo: far, hi: far, name: named(&effect.name[..n.min(effect.name.len())]), call: None },
        };
        Some(Said { word: Word::Hold, by: By::Answer(request), scope })
    }
    /// A child's missing rights. One it may not ask for, and every one in open, is a No. Outside open, one it
    /// may ask for is a question by its parent: no file's and no mode's hold passes it, an answer does. A free
    /// run could do the act with no question, so a child that lacks an implied act has a No on the free run
    /// itself. `m` is the mode `mode(m)` was made with.
    pub fn attenuate(lacks: &[Act], askable: &[Act], m: Mode) -> Vec<Said> {
        let about = |word, act, lo, hi| Said { word, by: By::Parent, scope: Scope { act: Some(act), lo, hi, name: Name::Any, call: None } };
        let mut said = Vec::new();
        for act in lacks {
            if m != Mode::Open && askable.contains(act) {
                said.push(about(Word::Ask, *act, Far::Within, Far::Reserved));
                if super::IMPLIED_ACTS.contains(act) { said.push(about(Word::No, Act::Run, Far::Guarded, Far::Guarded)); }
            } else {
                said.push(about(Word::No, *act, Far::Within, Far::Reserved));
            }
        }
        said
    }
}
use said::Said;
fn under(prefix: &[u64], name: &[u64]) -> bool { !prefix.is_empty() && prefix.len() <= name.len() && prefix.iter().zip(name).all(|(a, b)| a == b) }
fn covers(scope: &Scope, e: &Effect) -> bool {
    let f = far(e.act, e.at);
    scope.act.is_none_or(|act| act == e.act) && scope.lo <= f && f <= scope.hi && scope.call.is_none_or(|call| call == e.call) && match &scope.name {
        Name::Any => true,
        Name::Under(prefix) => under(prefix, &e.name),
        Name::But(list) => !list.iter().any(|prefix| under(prefix, &e.name)),
    }
}
/// Whether a scope could cover an effect of this act and place whose name is not known.
fn might(scope: &Scope, act: Act, at: At, call: u64) -> bool {
    let f = far(act, at);
    scope.act.is_none_or(|a| a == act) && scope.lo <= f && f <= scope.hi && scope.call.is_none_or(|c| c == call)
}
/// The first No that covers anything a free run of this call implies.
fn bars(said: &[Said], call: u64) -> Option<&Said> {
    said.iter().find(|s| s.word() == Word::No && IMPLIED_ACTS.iter().any(|act| IMPLIED_ATS.iter().any(|at| might(s.scope(), *act, *at, call))))
}
/// A run with no sandbox.
fn free(e: &Effect) -> bool { e.act == Act::Run && far(e.act, e.at) == Far::Guarded }
fn strength(said: &Said) -> u8 {
    match (said.word(), said.by()) {
        (Word::No, _) => 4,
        (Word::Hold, By::Answer(_) | By::Mode(Mode::Open)) => 3,
        (Word::Ask, _) => 2,
        (Word::Hold, _) => 1,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict { Refused, Ask, Held }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Decision { word: Verdict, by: By }
fn decide(said: &[Said], e: &Effect, present: bool, may_ask: bool) -> Decision {
    let mut best: Option<&Said> = None;
    for s in said { if covers(s.scope(), e) && best.is_none_or(|b| strength(s) > strength(b)) { best = Some(s); } }
    let (word, by) = match best {
        None => (Verdict::Ask, By::Nobody),
        Some(s) => (match s.word() { Word::No => Verdict::Refused, Word::Ask => Verdict::Ask, Word::Hold => Verdict::Held }, s.by()),
    };
    // A No on anything a free run implies is a No on the free run: before any question, as any No.
    if word != Verdict::Refused && free(e) && let Some(no) = bars(said, e.call) {
        return Decision { word: Verdict::Refused, by: no.by() };
    }
    match word {
        Verdict::Ask if !may_ask => Decision { word: Verdict::Refused, by: By::Parent },
        Verdict::Ask if !present => Decision { word: Verdict::Refused, by: By::NoOperator },
        _ => Decision { word, by },
    }
}
struct Wants { must: Vec<Effect>, would: Vec<Effect> }
#[derive(Debug)]
struct Permit { word: Verdict, held: Vec<(Effect, By)>, asks: Vec<Effect>, refused: Option<(Effect, By)>, dropped: Vec<(Effect, By)> }
fn permit(said: &[Said], wants: &Wants, present: bool, may_ask: bool) -> Permit {
    let mut p = Permit { word: Verdict::Held, held: vec![], asks: vec![], refused: None, dropped: vec![] };
    for e in &wants.must {
        let d = decide(said, e, present, may_ask);
        match d.word {
            Verdict::Held => p.held.push((e.clone(), d.by)),
            Verdict::Ask => p.asks.push(e.clone()),
            Verdict::Refused => if p.refused.is_none() { p.refused = Some((e.clone(), d.by)) },
        }
        p.word = p.word.min(d.word);
    }
    for e in &wants.would {
        let d = decide(said, e, present, may_ask);
        match d.word {
            Verdict::Held => p.held.push((e.clone(), d.by)),
            // dropped because of a No, not for want of somebody to ask: the result says so in one line
            Verdict::Refused if said.iter().any(|s| s.word() == Word::No && covers(s.scope(), e)) || free(e) && bars(said, e.call).is_some() => p.dropped.push((e.clone(), d.by)),
            _ => {}
        }
    }
    p
}
// --- a tiny generator -------------------------------------------------------
struct Rng(u64);
impl Rng { fn next(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
const FARS: [Far; 6] = [Far::Within, Far::Change, Far::Commit, Far::Beyond, Far::Guarded, Far::Reserved];
fn scope(r: &mut Rng) -> Scope {
    let (a, b) = (FARS[r.next(6) as usize], FARS[r.next(6) as usize]);
    Scope { act: if r.next(3) == 0 { None } else { Some(ACTS[r.next(13) as usize]) }, lo: a.min(b), hi: a.max(b),
        name: match r.next(3) { 0 => Name::Any, 1 => Name::Under(vec![r.next(2)]), _ => Name::But(vec![vec![r.next(2)]]) },
        call: if r.next(3) == 0 { Some(r.next(2)) } else { None } }
}
fn effect(r: &mut Rng) -> Effect { Effect { act: ACTS[r.next(13) as usize], at: ATS[r.next(4) as usize], name: vec![r.next(2), r.next(2)], call: r.next(2) } }
const MODES: [Mode; 4] = [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open];
const WORDS: [Word; 3] = [Word::No, Word::Ask, Word::Hold];
fn files(r: &mut Rng) -> (Vec<Said>, Vec<Said>, Vec<Said>) {
    let own = (0..r.next(4)).map(|_| said::own_file(WORDS[r.next(3) as usize], scope(r))).collect();
    let project = (0..r.next(4)).filter_map(|_| said::project(WORDS[r.next(3) as usize], scope(r))).collect();
    let e = effect(r);
    let answers = (0..r.next(3)).filter_map(|i| said::answer(i, &e, if r.next(2) == 0 { Some(r.next(3) as usize) } else { None })).collect();
    (own, project, answers)
}
fn make(m: Mode, own: &[Said], project: &[Said], answers: &[Said], extra: &[Said]) -> Vec<Said> {
    let mut all = vec![said::reserved()];
    all.extend(said::mode(m)); all.extend_from_slice(own); all.extend_from_slice(project); all.extend_from_slice(answers); all.extend_from_slice(extra);
    all
}
fn main() {
    let mut r = Rng(0x9E3779B97F4A7C15);
    let mut n = 0u64;
    for _ in 0..400_000 {
        let (own, project, answers) = files(&mut r);
        let e = effect(&mut r);
        let m = MODES[r.next(4) as usize];
        let a = make(m, &own, &project, &answers, &[]);
        let d = decide(&a, &e, true, true);
        // 1 no_dominates
        if a.iter().any(|s| s.word() == Word::No && covers(s.scope(), &e)) { assert_eq!(d.word, Verdict::Refused); }
        // 2 open_refuses_only_by_no
        if m == Mode::Open {
            assert_ne!(d.word, Verdict::Ask, "{e:?} {a:?}");
            if d.word == Verdict::Refused { assert!(a.iter().any(|s| s.word() == Word::No && s.by() == d.by && (covers(s.scope(), &e) || free(&e) && bars(std::slice::from_ref(s), e.call).is_some()))); }
        }
        // free_only_without_no, reserved_never_contains
        if free(&e) && d.word != Verdict::Refused { assert!(bars(&a, e.call).is_none()); }
        if free(&e) && m == Mode::Open && !a.iter().any(|s| s.word() == Word::No && s.by() != By::Reserved) { assert_eq!(d, Decision { word: Verdict::Held, by: By::Mode(Mode::Open) }); }
        // 3 attenuate_narrows
        let lacks: Vec<Act> = ACTS.iter().copied().filter(|_| r.next(3) == 0).collect();
        let askable: Vec<Act> = ACTS.iter().copied().filter(|_| r.next(2) == 0).collect();
        let child = make(m, &own, &project, &answers, &said::attenuate(&lacks, &askable, m));
        let c = decide(&child, &e, true, r.next(2) == 0);
        assert!(c.word <= d.word);
        // lacking_is_denied, lent_only_by_answer
        if lacks.contains(&e.act) && (!askable.contains(&e.act) || m == Mode::Open) { assert_eq!(c.word, Verdict::Refused); }
        if lacks.contains(&e.act) && c.word == Verdict::Held { assert!(matches!(c.by, By::Answer(_))); }
        if free(&e) && lacks.iter().any(|act| IMPLIED_ACTS.contains(act)) { assert_eq!(c.word, Verdict::Refused); }
        // 4 project_only_narrows
        let bare = decide(&make(m, &own, &[], &answers, &[]), &e, true, true);
        assert!(d.word <= bare.word, "{e:?} {project:?}");
        // 6 mode_monotone
        for looser in MODES { if looser >= m { assert!(decide(&make(looser, &own, &project, &answers, &[]), &e, true, true).word >= d.word, "{m:?}->{looser:?} {e:?} {a:?}"); } }
        // 7 held_names_its_grant
        if d.word == Verdict::Held { assert!(a.iter().any(|s| s.word() == Word::Hold && s.by() == d.by && covers(s.scope(), &e))); }
        // 8 guarded_needs_answer_or_open
        if d.word == Verdict::Held && far(e.act, e.at) == Far::Guarded {
            assert!(d.by == By::Mode(Mode::Open) || matches!(d.by, By::Answer(_)) && a.iter().any(|s| s.by() == d.by && s.scope().call == Some(e.call) && s.scope().act == Some(e.act) && s.scope().lo == Far::Guarded && covers(s.scope(), &e)));
        }
        // reserved is refused in every mode
        if far(e.act, e.at) == Far::Reserved { assert_eq!(d.word, Verdict::Refused); }
        // no operator: never Ask
        assert_ne!(decide(&a, &e, false, true).word, Verdict::Ask);
        // 9 would_never_asks
        let w = Wants { must: vec![e.clone()], would: vec![effect(&mut r)] };
        let p = permit(&a, &w, true, true);
        assert_eq!(p.word, d.word); assert!(p.asks.len() <= 1);
        // 5 only_operator_widens: a statement whose removal lowers the decision is a Hold by OwnFile, Answer or Mode
        for i in 0..a.len() { let mut less = a.clone(); let gone = less.remove(i);
            if decide(&less, &e, true, true).word < d.word { assert!(matches!(gone.by(), By::OwnFile | By::Answer(_) | By::Mode(_)), "{gone:?}"); assert_eq!(gone.word(), Word::Hold); } }
        n += 1;
    }
    // the bridge: on today's inputs decide equals approval::standing
    #[derive(Clone, Copy, PartialEq, Debug)] enum Standing { Held, Ask, Off }
    fn standing(mode: Mode, class: Far, declared: Option<Standing>) -> Standing {
        match (mode, declared) {
            (_, Some(Standing::Off)) => Standing::Off,
            (Mode::Open, _) => Standing::Held,
            (_, Some(Standing::Ask)) => Standing::Ask,
            (_, Some(Standing::Held)) => match (class, mode) { (Far::Guarded, _) => Standing::Ask, (Far::Change | Far::Commit, Mode::Confirm) => Standing::Ask, _ => Standing::Held },
            (_, None) => match (class, mode) { (Far::Within, _) => Standing::Held, (Far::Change, Mode::Auto | Mode::Flow) => Standing::Held, (Far::Commit, Mode::Flow) => Standing::Held, _ => Standing::Ask },
        }
    }
    let samples = [(Act::Read, At::Tree), (Act::Write, At::Tree), (Act::Commit, At::Tree), (Act::Reach, At::Beyond), (Act::Run, At::Guarded)];
    for m in MODES { for (act, at) in samples { for declared in [None, Some(Standing::Held), Some(Standing::Ask), Some(Standing::Off)] {
        let e = Effect { act, at, name: vec![1], call: 1 };
        let whole = Scope { act: Some(act), lo: Far::Within, hi: Far::Reserved, name: Name::Any, call: None };
        let own: Vec<Said> = declared.map(|d| said::own_file(match d { Standing::Held => Word::Hold, Standing::Ask => Word::Ask, Standing::Off => Word::No }, whole.clone())).into_iter().collect();
        let got = match decide(&make(m, &own, &[], &[], &[]), &e, true, true).word { Verdict::Held => Standing::Held, Verdict::Ask => Standing::Ask, Verdict::Refused => Standing::Off };
        assert_eq!(got, standing(m, far(act, at), declared), "{m:?} {act:?} {declared:?}");
    } } }
    // open, nothing configured: a web origin and a free run are held; a project's list and a never still say no
    let web = Effect { act: Act::Fetch, at: At::Beyond, name: vec![7], call: 1 };
    let only = said::project(Word::No, Scope { act: Some(Act::Fetch), lo: Far::Beyond, hi: Far::Beyond, name: Name::But(vec![vec![8]]), call: None }).unwrap();
    let never = said::project(Word::No, Scope { act: Some(Act::Run), lo: Far::Guarded, hi: Far::Guarded, name: Name::Under(vec![5, 6]), call: None }).unwrap();
    let open = make(Mode::Open, &[], &[], &[], &[]);
    assert_eq!(decide(&open, &web, true, true), Decision { word: Verdict::Held, by: By::Mode(Mode::Open) });
    assert_eq!(decide(&make(Mode::Flow, &[], &[], &[], &[]), &web, true, true), Decision { word: Verdict::Ask, by: By::Nobody });
    assert_eq!(decide(&make(Mode::Open, &[], &[only], &[], &[]), &web, true, true), Decision { word: Verdict::Refused, by: By::Project });
    let push = Wants { must: vec![Effect { act: Act::Run, at: At::Tree, name: vec![5, 6, 9], call: 2 }], would: vec![Effect { act: Act::Run, at: At::Guarded, name: vec![5, 6, 9], call: 2 }] };
    assert_eq!(permit(&open, &push, true, true).held.len(), 2, "free in open");
    let contained = permit(&make(Mode::Open, &[], &[never], &[], &[]), &push, true, true);
    assert_eq!((contained.word, contained.held.len(), contained.dropped.len()), (Verdict::Held, 1, 1), "a never contains, it does not refuse, and it is said");
    let flow = permit(&make(Mode::Flow, &[], &[], &[], &[]), &push, true, true);
    assert_eq!((flow.held.len(), flow.dropped.len()), (1, 0), "contained in flow, no box, nothing to say");
    // a file that turns the network off: a plain command in open runs in the sandbox, and the permit says who said no
    let off = said::own_file(Word::No, Scope { act: Some(Act::Reach), lo: Far::Within, hi: Far::Reserved, name: Name::Any, call: None });
    let plain = permit(&make(Mode::Open, &[off.clone()], &[], &[], &[]), &push, true, true);
    assert_eq!((plain.word, plain.held.len(), plain.dropped.len(), plain.dropped[0].1), (Verdict::Held, 1, 1, By::OwnFile));
    // and a call that says "outside" is refused before any box, in every mode
    let outside = Wants { must: vec![push.would[0].clone()], would: vec![] };
    for m in MODES { assert_eq!(permit(&make(m, &[off.clone()], &[], &[], &[]), &outside, true, true).refused.as_ref().map(|r| r.1), Some(By::OwnFile)); }
    // a project's web list does not contain a command: Fetch is not implied
    let list = said::project(Word::No, Scope { act: Some(Act::Fetch), lo: Far::Beyond, hi: Far::Beyond, name: Name::But(vec![vec![8]]), call: None }).unwrap();
    assert_eq!(permit(&make(Mode::Open, &[], &[list], &[], &[]), &push, true, true).held.len(), 2);
    println!("{n} cases: every law held");
}
