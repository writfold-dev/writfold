use super::*;

fn up(cancels: &Cancels, agent: u32) -> bool {
    cancels.flag(AgentId(agent)).load(Ordering::Relaxed)
}

#[test]
fn a_stop_sets_only_the_flags_it_names_and_settling_clears_them() {
    let cancels = Cancels::default();
    cancels.stop(AgentId(1), &[AgentId(1), AgentId(3)]);
    assert!(up(&cancels, 1) && up(&cancels, 3));
    assert!(!up(&cancels, 0) && !up(&cancels, 2));
    cancels.settle(AgentId(1));
    assert!(!up(&cancels, 1) && !up(&cancels, 3));
}

#[test]
fn an_ending_session_stops_every_request_now_and_later_and_no_interrupt_undoes_it() {
    let cancels = Cancels::default();
    let main = cancels.flag(AgentId::MAIN);
    cancels.end();
    assert!(main.load(Ordering::Relaxed));
    // An agent that asks only now is stopped as it starts.
    assert!(cancels.flag(AgentId(7)).load(Ordering::Relaxed));
    cancels.settle(AgentId::MAIN);
    assert!(main.load(Ordering::Relaxed));
}

#[test]
fn a_request_still_out_stays_stopped_when_the_next_one_gets_a_flag() {
    let cancels = Cancels::default();
    let first = cancels.flag(AgentId(1));
    cancels.stop(AgentId(1), &[AgentId(1)]);
    cancels.settle(AgentId(1));
    assert!(first.load(Ordering::Relaxed));
    assert!(!up(&cancels, 1));
}

#[test]
fn a_prompt_beside_a_request_leaves_it_under_the_flag_a_later_stop_sets() {
    let cancels = Cancels::default();
    let out = cancels.flag(AgentId::MAIN);
    cancels.settle(AgentId::MAIN);
    cancels.stop(AgentId::MAIN, &[AgentId::MAIN]);
    assert!(out.load(Ordering::Relaxed));
}

#[test]
fn a_withdrawn_request_is_stopped_and_the_next_one_is_not() {
    let cancels = Cancels::default();
    let out = cancels.flag(AgentId(2));
    cancels.withdraw(AgentId(2));
    assert!(out.load(Ordering::Relaxed));
    assert!(!up(&cancels, 2));
}
