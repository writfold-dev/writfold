//! The authority kernel over made-up lists. Its laws are proved
//! (`Calculus.Authority`); these hold the cases the design names.
use super::*;
use crate::guard::Decision;
use alloc::vec;

fn effect(act: Act, at: At, name: &[u64], call: u64) -> Effect {
    Effect {
        act,
        at,
        name: name.to_vec(),
        call,
    }
}

fn scope(act: Act, lo: Far, hi: Far, name: Name) -> Scope {
    Scope {
        act: Some(act),
        lo,
        hi,
        name,
        call: None,
    }
}

/// A session in `of`, with the reserved places and these statements.
fn session(of: Mode, more: &[Said]) -> Vec<Said> {
    let mut said = vec![reserved()];
    said.extend(mode(of));
    said.extend_from_slice(more);
    said
}

fn word(said: &[Said], effect: &Effect) -> (Decision, By) {
    let decided = decide(said, effect, true, true);
    (decided.word, decided.by)
}

#[test]
fn open_holds_what_others_ask_and_a_projects_list_still_says_no() {
    let web = effect(Act::Reach, At::Beyond, &[7], 1);
    let only = project(
        Word::No,
        scope(
            Act::Reach,
            Far::Beyond,
            Far::Beyond,
            Name::But(vec![vec![8]]),
        ),
    );
    assert_eq!(
        word(&session(Mode::Open, &[]), &web),
        (Decision::Pass, By::Mode(Mode::Open))
    );
    assert_eq!(
        word(&session(Mode::Flow, &[]), &web),
        (Decision::Ask, By::Nobody)
    );
    assert_eq!(
        word(&session(Mode::Open, only.as_slice()), &web),
        (Decision::Deny, By::Project)
    );
}

#[test]
fn a_never_takes_the_free_run_and_leaves_the_call_in_the_sandbox() {
    let name: &[u64] = &[5, 6, 9];
    let must = [effect(Act::Run, At::Tree, name, 2)];
    let would = [effect(Act::Run, At::Guarded, name, 2)];
    let never = project(
        Word::No,
        scope(
            Act::Run,
            Far::Guarded,
            Far::Guarded,
            Name::Under(vec![5, 6]),
        ),
    );
    let open = permit(&session(Mode::Open, &[]), &must, &would, true, true);
    assert_eq!((open.word, open.held.len()), (Decision::Pass, 2));
    let kept = permit(
        &session(Mode::Open, never.as_slice()),
        &must,
        &would,
        true,
        true,
    );
    assert_eq!((kept.word, kept.held.len()), (Decision::Pass, 1));
    let dropped = Named {
        would: true,
        at: 0,
        by: By::Project,
    };
    assert_eq!(kept.dropped, [dropped]);
    let flow = permit(&session(Mode::Flow, &[]), &must, &would, true, true);
    assert_eq!(
        (flow.held.len(), flow.dropped.len(), flow.asks.len()),
        (1, 0, 0)
    );
}

#[test]
fn a_call_asks_about_what_it_must_and_names_the_first_refusal() {
    let must = [
        effect(Act::Write, At::Tree, &[1], 3),
        effect(Act::Reach, At::Beyond, &[2], 3),
        effect(Act::Write, At::Reserved, &[3], 3),
    ];
    let permitted = permit(&session(Mode::Auto, &[]), &must, &[], true, true);
    assert_eq!(permitted.word, Decision::Deny);
    assert_eq!(permitted.asks, [1]);
    assert_eq!(
        permitted.refused,
        Some(Named {
            would: false,
            at: 2,
            by: By::Reserved
        })
    );
}

#[test]
fn a_guarded_effect_is_passed_by_the_answer_to_its_own_call() {
    let push = effect(Act::Push, At::Guarded, &[1], 4);
    let wide = scope(Act::Push, Far::Within, Far::Reserved, Name::Any);
    assert_eq!(answer(1, &push, Some(0)), None);
    let held = [own_file(Word::Hold, wide)];
    assert_eq!(word(&session(Mode::Flow, &held), &push).0, Decision::Ask);
    let yes: Vec<Said> = answer(2, &push, None).into_iter().collect();
    let said = session(Mode::Flow, &yes);
    assert_eq!(word(&said, &push), (Decision::Pass, By::Answer(2)));
    let later = effect(Act::Push, At::Guarded, &[1], 5);
    assert_eq!(word(&said, &later).0, Decision::Ask);
}

#[test]
fn an_answer_covers_neither_another_target_nor_another_rung() {
    let page = effect(Act::Fetch, At::Beyond, &[7], 1);
    let yes: Vec<Said> = answer(1, &page, None).into_iter().collect();
    let said = session(Mode::Auto, &yes);
    assert_eq!(word(&said, &page).0, Decision::Pass);
    let redirected = effect(Act::Fetch, At::Beyond, &[8], 1);
    assert_eq!(word(&said, &redirected).0, Decision::Ask);
    let inward = effect(Act::Fetch, At::Guarded, &[7], 1);
    assert_eq!(word(&said, &inward).0, Decision::Ask);
    let under = effect(Act::Fetch, At::Beyond, &[7, 2], 9);
    assert_eq!(word(&said, &under).0, Decision::Ask);
    let wide: Vec<Said> = answer(2, &page, Some(1)).into_iter().collect();
    let session_of = session(Mode::Auto, &wide);
    assert_eq!(word(&session_of, &under).0, Decision::Pass);
    assert_eq!(word(&session_of, &redirected).0, Decision::Ask);
}

#[test]
fn a_child_is_refused_what_it_lacks_and_a_question_it_may_not_put() {
    let said = session(Mode::Open, &attenuate(&[Act::Reach], &[], Mode::Open));
    let reach = effect(Act::Reach, At::Beyond, &[1], 1);
    let free = effect(Act::Run, At::Guarded, &[1], 1);
    let run = effect(Act::Run, At::Tree, &[1], 1);
    assert_eq!(word(&said, &reach), (Decision::Deny, By::Parent));
    assert_eq!(word(&said, &free), (Decision::Deny, By::Parent));
    assert_eq!(word(&said, &run).0, Decision::Pass);
    let asked = session(Mode::Auto, &[]);
    let refused = |present, may_ask| decide(&asked, &reach, present, may_ask);
    assert_eq!(refused(true, false).by, By::Parent);
    assert_eq!(refused(false, true).by, By::NoOperator);
    assert_eq!(
        project(
            Word::Hold,
            scope(Act::Run, Far::Within, Far::Within, Name::Any)
        ),
        None
    );
}

#[test]
fn a_prefix_of_no_word_covers_nothing() {
    let run = effect(Act::Run, At::Tree, &[1], 1);
    let none = scope(Act::Run, Far::Within, Far::Within, Name::Under(Vec::new()));
    assert!(!covers(&none, &run));
    let mut call = scope(Act::Run, Far::Within, Far::Within, Name::Any);
    call.call = Some(2);
    assert!(!covers(&call, &run));
    assert_eq!(rule(1, false, 1).word(), Word::Ask);
    assert_eq!(strength(&rule(1, true, 1)), 6);
}

#[test]
fn a_no_about_anything_a_free_run_implies_keeps_it_in_the_sandbox() {
    let free = effect(Act::Run, At::Guarded, &[1], 1);
    let write = scope(Act::Write, Far::Within, Far::Reserved, Name::Any);
    let off = own_file(Word::No, write);
    let said = session(Mode::Open, core::slice::from_ref(&off));
    assert_eq!(word(&said, &free), (Decision::Deny, By::OwnFile));
    assert_eq!(bars(&said, 1), Some(By::OwnFile));
    let asking = session(Mode::Auto, core::slice::from_ref(&off));
    assert_eq!(word(&asking, &free).0, Decision::Deny);
    let fetch = scope(Act::Fetch, Far::Within, Far::Reserved, Name::Any);
    let page = own_file(Word::No, fetch);
    let said = session(Mode::Open, core::slice::from_ref(&page));
    assert_eq!(word(&said, &free), (Decision::Pass, By::Mode(Mode::Open)));
    assert!(might(page.scope(), Act::Fetch, At::Beyond, 1));
    assert!(free_run(Act::Run, At::Guarded));
}

#[test]
fn content_goes_to_another_provider_by_a_hold_and_in_open() {
    let send = effect(Act::Send, At::Beyond, &[7], 1);
    let none = session(Mode::Auto, &[]);
    assert_eq!(word(&none, &send).0, Decision::Ask);
    let to = scope(Act::Send, Far::Beyond, Far::Beyond, Name::Under(vec![7]));
    let allowed = session(Mode::Auto, &[own_file(Word::Hold, to)]);
    assert_eq!(word(&allowed, &send), (Decision::Pass, By::OwnFile));
    let other = effect(Act::Send, At::Beyond, &[8], 1);
    assert_eq!(word(&allowed, &other).0, Decision::Ask);
    let open = session(Mode::Open, &[]);
    assert_eq!(word(&open, &other).0, Decision::Pass);
}

/// A child of a session in `of` that lacks `lacks` and may be lent `askable`.
fn child(of: Mode, lacks: &[Act], askable: &[Act]) -> Vec<Said> {
    session(of, &attenuate(lacks, askable, of))
}

#[test]
fn a_lent_right_is_asked_about_and_only_an_answer_passes_it() {
    let write = effect(Act::Write, At::Tree, &[1], 1);
    let lacks = [Act::Write];
    let holds = own_file(
        Word::Hold,
        scope(Act::Write, Far::Within, Far::Reserved, Name::Any),
    );
    let off = own_file(
        Word::No,
        scope(Act::Write, Far::Within, Far::Reserved, Name::Any),
    );
    let yes: Vec<Said> = answer(7, &write, None).into_iter().collect();
    let session_yes: Vec<Said> = answer(8, &write, Some(1)).into_iter().collect();
    let whole_yes: Vec<Said> = answer_whole(9, &write).into_iter().collect();
    assert_eq!(yes.len(), 1);
    assert_eq!(session_yes.len(), 1);
    assert_eq!(whole_yes.len(), 1);
    for of in [Mode::Confirm, Mode::Auto, Mode::Flow] {
        let mut said = child(of, &lacks, &lacks);
        // Neither the mode nor the operator's file nor a session answer gives it back (#1353).
        said.push(holds.clone());
        said.extend_from_slice(&session_yes);
        said.extend_from_slice(&whole_yes);
        assert_eq!(word(&said, &write).0, Decision::Ask);
        assert_eq!(
            decide(&said, &write, false, true).word,
            Decision::Deny,
            "nobody to ask"
        );
        said.extend_from_slice(&yes);
        assert_eq!(word(&said, &write), (Decision::Pass, By::Answer(7)));
        let other = effect(Act::Write, At::Tree, &[1], 2);
        assert_eq!(word(&said, &other).0, Decision::Ask);
        said.push(off.clone());
        assert_eq!(word(&said, &write), (Decision::Deny, By::OwnFile));
    }
    // Open lends nothing.
    let said = child(Mode::Open, &lacks, &lacks);
    assert_eq!(word(&said, &write), (Decision::Deny, By::Parent));
}

#[test]
fn a_lent_right_a_free_run_implies_keeps_the_run_in_the_sandbox() {
    let free = effect(Act::Run, At::Guarded, &[1], 1);
    let lacks = [Act::Write];
    let mut said = child(Mode::Auto, &lacks, &lacks);
    assert_eq!(word(&said, &free), (Decision::Deny, By::Parent));
    said.extend(answer(3, &free, None));
    assert_eq!(
        word(&said, &free),
        (Decision::Deny, By::Parent),
        "no answer overrides it"
    );
    // A lent act no free run implies leaves the run alone.
    let lacks = [Act::Fetch];
    let said = child(Mode::Open, &lacks, &[]);
    assert_eq!(word(&said, &free).0, Decision::Pass);
    let said = child(Mode::Auto, &lacks, &lacks);
    assert_eq!(word(&said, &free).0, Decision::Ask);
}

#[test]
fn confirm_asks_before_a_write_beyond_the_tree() {
    let beyond = effect(Act::Write, At::Beyond, &[1], 1);
    let holds = own_file(
        Word::Hold,
        scope(Act::Write, Far::Within, Far::Reserved, Name::Any),
    );
    let said = session(Mode::Confirm, core::slice::from_ref(&holds));
    assert_eq!(word(&said, &beyond).0, Decision::Ask);
    let read = effect(Act::Read, At::Beyond, &[1], 1);
    let holds = own_file(
        Word::Hold,
        scope(Act::Read, Far::Within, Far::Reserved, Name::Any),
    );
    let said = session(Mode::Confirm, core::slice::from_ref(&holds));
    assert_eq!(word(&said, &read).0, Decision::Pass);
}

/// The session yes to a run past the sandbox answers that run and no other.
#[test]
fn a_session_yes_to_a_free_run_is_for_that_very_run() {
    let shown = Run {
        words: vec![1, 2, 3],
        folder: vec![7],
        network: false,
        binds: vec![Bind {
            path: vec![8],
            write: false,
        }],
    };
    let free = Effect {
        act: Act::Run,
        at: At::Guarded,
        name: Vec::new(),
        call: 9,
    };
    let said = again(1, &shown, &shown.clone(), &free);
    assert!(said.is_some_and(|one| one.scope().call == Some(9) && covers(one.scope(), &free)));
    let mut others = Vec::new();
    for change in 0..7 {
        let mut now = shown.clone();
        match change {
            0 => now.words = vec![1, 2],
            1 => now.words = vec![1, 2, 3, 4],
            2 => now.folder = vec![6],
            3 => now.network = true,
            4 => now.binds[0].write = true,
            5 => now.binds[0].path = vec![9],
            _ => now.binds.clear(),
        }
        others.push(now);
    }
    for now in others {
        assert_eq!(again(1, &shown, &now, &free), None, "{now:?}");
    }
    let push = Effect {
        act: Act::Push,
        ..free.clone()
    };
    assert_eq!(
        again(1, &shown, &shown, &push),
        None,
        "no other guarded act"
    );
}

/// An empty beginning is no answer; the whole act is asked for by name, and
/// neither is given for what is guarded.
#[test]
fn an_empty_beginning_gives_no_answer() {
    let named = effect(Act::Reach, At::Beyond, &[1, 2], 3);
    let bare = effect(Act::Reach, At::Beyond, &[], 3);
    assert_eq!(answer(1, &named, Some(0)), None);
    assert_eq!(answer(1, &bare, Some(2)), None);
    let every = answer_whole(1, &bare).map(|said| said.scope().name.clone());
    assert_eq!(every, Some(Name::Any));
    assert_eq!(
        answer_whole(1, &effect(Act::Run, At::Guarded, &[], 3)),
        None
    );
}

/// Starting a command from its held effects (#1352): every bind has a held
/// effect, and a free run needs a held `Run` at `Guarded`.
#[test]
fn binds_starts_from_held_effects_alone() {
    use crate::guard::Fact;
    let run_tree = effect(Act::Run, At::Tree, &[1], 1);
    let run_free = effect(Act::Run, At::Guarded, &[1], 1);
    let gate_tree = effect(Act::Gate, At::Tree, &[], 1);
    let write_tree = effect(Act::Write, At::Tree, &[], 1);
    let write_reserved = effect(Act::Write, At::Reserved, &[9], 1);
    let reach = effect(Act::Reach, At::Beyond, &[], 1);
    let read_beyond = effect(Act::Read, At::Beyond, &[2, 3], 1);
    let write_beyond = effect(Act::Write, At::Beyond, &[4, 5], 1);

    assert_eq!(binds(&[], Fact::Met), Start::Refused(NoStart::NotHeld));
    assert_eq!(
        binds(&[write_tree.clone(), reach.clone()], Fact::Met),
        Start::Refused(NoStart::NotHeld)
    );
    assert_eq!(
        binds(core::slice::from_ref(&run_tree), Fact::Unmet),
        Start::Refused(NoStart::Uncontained)
    );
    assert_eq!(
        binds(core::slice::from_ref(&run_tree), Fact::Unknown),
        Start::Refused(NoStart::Uncontained)
    );
    assert_eq!(
        binds(core::slice::from_ref(&run_free), Fact::Unmet),
        Start::Free
    );
    assert_eq!(binds(&[run_tree.clone(), run_free], Fact::Met), Start::Free);
    assert_eq!(
        binds(&[gate_tree.clone(), reach.clone()], Fact::Met),
        Start::Contained {
            write: false,
            network: true,
            binds: Vec::new(),
        }
    );
    assert_eq!(
        binds(
            &[
                run_tree,
                write_tree,
                write_reserved,
                reach,
                read_beyond,
                write_beyond,
            ],
            Fact::Met
        ),
        Start::Contained {
            write: true,
            network: true,
            binds: vec![
                Bind {
                    path: vec![2, 3],
                    write: false,
                },
                Bind {
                    path: vec![4, 5],
                    write: true,
                },
            ],
        }
    );
}
