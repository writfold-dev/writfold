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
