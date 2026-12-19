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
