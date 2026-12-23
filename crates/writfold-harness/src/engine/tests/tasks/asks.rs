//! What the box about a command left running is told (#989).
use super::told::waiting;
use super::*;
use crate::detail::Lasting;
use crate::event::View;
use writfold_core::guard::Decision;

/// Ask for `args`, the host having foreseen `writable`, and what the box
/// that rises says of a command that keeps running.
fn asked(args: &str, writable: Option<&[&str]>) -> Vec<Option<Lasting>> {
    let mut at = waiting();
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = args.into();
    at.outside.running.clear();
    at.send(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![run],
    });
    let consulted = at.outside.consults.iter().find_map(|(_, _, _, call)| *call);
    if let (Some(call), Some(folders)) = (consulted, writable) {
        at.fact(TaskFact::Foreseen {
            call,
            writable: folders.iter().map(|one| (*one).to_owned()).collect(),
            life_s: 7200,
        });
    }
    let mut raised = Vec::new();
    for (agent, site, consult, call) in std::mem::take(&mut at.outside.consults) {
        raised.extend(at.send(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict {
                decision: Decision::Ask,
                ..Verdict::pass()
            },
        }));
    }
    (raised.into_iter())
        .filter_map(|command| match command {
            Command::Show(View::Asked { detail, .. }) => Some(detail.lasting),
            _ => None,
        })
        .collect()
}

#[test]
fn the_box_of_a_lasting_call_names_its_folders_its_network_and_its_hours() {
    let got = asked(
        r#"{"background":true,"network":true,"write":true}"#,
        Some(&["dist", "node_modules"]),
    );
    let want = Lasting {
        writable: Some(vec!["dist".into(), "node_modules".into()]),
        network: true,
        hours: 2,
    };
    assert_eq!(got, [Some(want)]);
    // Folders the host did not name are not said to be none.
    let got = asked(r#"{"background":true,"write":true,"network":true}"#, None);
    let want = Lasting {
        writable: None,
        network: true,
        hours: 8,
    };
    assert_eq!(got, [Some(want)]);
    assert_eq!(asked(r#"{"network":true}"#, None), [None]);
}
