//! Continuing resting children via `mail` (owner or operator) (#1839).
use super::{AgentState, LifecycleHow, TurnOwner, TurnResult, working_children_in_session};
use crate::{
    engine::{Engine, Tree, agents::report, steer::Waiting},
    event::Command,
    id::{AgentId, CallId},
    tool::{Coverage, Status},
};
use writfold_core::native::{
    authority::Act,
    budget,
    fleet::{self, Admit},
    grants, wait,
};

/// Parse `wait` arguments JSON: `{"handles": [...], "seconds": N}`.
pub(crate) fn parse_wait_args(args: &str) -> Result<(Vec<String>, Option<u64>), String> {
    if args.trim().is_empty() {
        return Ok((Vec::new(), None));
    }
    let mut handles = Vec::new();
    let mut seconds = None;
    let body = args
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| "wait: arguments must be a JSON object".to_owned())?;
    let mut chars = body.chars().peekable();
    loop {
        skip_ws_comma(&mut chars);
        if chars.peek().is_none() {
            break;
        }
        let key =
            read_json_str(&mut chars).ok_or_else(|| "wait: expected string key".to_owned())?;
        skip_ws(&mut chars);
        if chars.next() != Some(':') {
            return Err("wait: expected `:`".into());
        }
        skip_ws(&mut chars);
        match key.as_str() {
            "handles" => handles = read_json_str_list(&mut chars)?,
            "seconds" => seconds = read_wait_seconds(&mut chars)?,
            _ => return Err(format!("wait: unknown argument `{key}`")),
        }
    }
    Ok((handles, seconds))
}

fn skip_ws(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while chars.next_if(|c| c.is_whitespace()).is_some() {}
}

fn skip_ws_comma(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
}

fn read_json_str_list(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<Vec<String>, String> {
    if chars.next() != Some('[') {
        return Err("wait: `handles` must be a list of strings".into());
    }
    let mut items = Vec::new();
    loop {
        skip_ws_comma(chars);
        if chars.next_if_eq(&']').is_some() {
            return Ok(items);
        }
        items.push(read_json_str(chars).ok_or_else(|| "wait: handle must be a string".to_owned())?);
    }
}

fn read_wait_seconds(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<Option<u64>, String> {
    let word: String = std::iter::from_fn(|| chars.next_if(|c| c.is_ascii_digit())).collect();
    if word.is_empty() {
        let null: String =
            std::iter::from_fn(|| chars.next_if(|c| c.is_ascii_alphabetic())).collect();
        if null != "null" {
            return Err("wait: `seconds` must be a non-negative integer".into());
        }
        return Ok(None);
    }
    word.parse::<u64>()
        .map(Some)
        .map_err(|_| "wait: invalid `seconds`".to_owned())
}

/// Parse `mail` args: either plain text, or JSON `{"text": "...", "requests": N}`.
pub(crate) fn parse_mail_args(args: &str) -> (String, Option<u64>) {
    let trimmed = args.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return (args.to_owned(), None);
    }
    let Some(body) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return (args.to_owned(), None);
    };
    let mut text = None;
    let mut requests = None;
    let mut chars = body.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        if chars.peek().is_none() {
            break;
        }
        let Some(key) = read_json_str(&mut chars) else {
            return (args.to_owned(), None);
        };
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.next() != Some(':') {
            return (args.to_owned(), None);
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if key == "text" {
            let Some(val) = read_json_str(&mut chars) else {
                return (args.to_owned(), None);
            };
            text = Some(val);
        } else if key == "requests" {
            let word: String =
                std::iter::from_fn(|| chars.next_if(|c| c.is_ascii_digit())).collect();
            requests = word.parse::<u64>().ok();
        } else {
            return (args.to_owned(), None);
        }
    }
    match text {
        Some(t) => (t, requests),
        None => (args.to_owned(), None),
    }
}

fn read_json_str(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
}

/// Owner writing `mail` to a resting child continues it as turn N+1 (#1839),
/// only after the child's last result was told (`native::wait::may_continue`).
pub(crate) fn continue_resting(
    engine: &mut Engine,
    caller: AgentId,
    call_id: CallId,
    child: AgentId,
    text: String,
    requests: Option<u64>,
    out: &mut Vec<Command>,
) {
    let caller_req = engine
        .agents
        .get(&caller)
        .map_or(0, |s| s.life.last_call_req);
    let told_at = engine
        .agents
        .get(&child)
        .and_then(|s| s.life.last_result.as_ref())
        .and_then(|r| r.told_at_req);
    let has_result = engine
        .agents
        .get(&child)
        .is_some_and(|s| s.life.last_result.is_some());
    if has_result && !wait::may_continue(told_at, caller_req) {
        return engine.returned(
            call_id,
            report(
                Status::Error,
                "its turn ended before this was read; its result is in this request".into(),
            ),
            out,
        );
    }
    let max_live = engine.limits.live;
    if working_children_in_session(engine) >= usize::from(max_live) {
        return engine.returned(
            call_id,
            report(
                Status::Error,
                format!("not started: {max_live} children work; wait for one"),
            ),
            out,
        );
    }
    let Some(parent_b) = engine.agents.get(&caller).map(|s| s.budget) else {
        return;
    };
    let asked = requests.unwrap_or(engine.limits.child_fuel);
    let cap = parent_b.fuel.saturating_sub(1);
    let (left, kid, verdict) = budget::child(parent_b, asked, cap, max_live);
    if let Some(why) =
        crate::engine::allowance::unmet((verdict, kid.fuel), requests, parent_b.fuel, max_live)
    {
        return engine.returned(
            call_id,
            report(Status::Error, format!("not started: {why}")),
            out,
        );
    }
    start_continued_turn(engine, (caller, call_id, child), (left, kid), text, out);
}

fn start_continued_turn(
    engine: &mut Engine,
    (caller, call_id, child): (AgentId, CallId, AgentId),
    (left, kid): (budget::Budget, budget::Budget),
    text: String,
    out: &mut Vec<Command>,
) {
    let (Some(parent_spawn), Some(parent_plan), Some(parent_write)) = (
        engine.agents.get(&caller).map(|s| s.holds(Act::Spawn)),
        engine.agents.get(&caller).map(|s| s.holds(Act::Plan)),
        engine.agents.get(&caller).map(|s| s.holds(Act::Write)),
    ) else {
        return;
    };
    let Some((asked_write, asked_plan, own_tree)) = engine.agents.get(&child).map(|s| {
        (
            s.life.asked_write,
            s.life.asked_plan,
            matches!(s.tree, Tree::Own(_)),
        )
    }) else {
        return;
    };
    let shared_write = asked_write && !own_tree;
    let holder = match engine.writer {
        Some(w) if w == caller => fleet::Holder::Parent,
        None => fleet::Holder::Free,
        Some(_) => fleet::Holder::Other,
    };
    let admitted = fleet::admit(shared_write, parent_write, false, holder);
    if shared_write && admitted == Admit::Refuse {
        return engine.returned(
            call_id,
            report(
                Status::Error,
                "not started: the shared tree has a writer; wait for it".into(),
            ),
            out,
        );
    }
    let (kept_plan, kid_plan) =
        grants::lend(parent_spawn, parent_plan, asked_plan).unwrap_or((parent_plan, false));
    if let Some(parent) = engine.agents.get_mut(&caller) {
        parent.budget = left;
        if parent_plan && !kept_plan {
            parent.drop_act(Act::Plan);
            parent.life.lent_plan = true;
        }
    }
    if admitted == Admit::Lend {
        engine.writer = Some(child);
    }
    let Some(next_turn) = engine.agents.get_mut(&child).map(|c| {
        c.life.turn_num = c.life.turn_num.saturating_add(1);
        c.life.state = AgentState::Working;
        c.life.owner = Some(TurnOwner::Turn(caller));
        c.life.budget_owner = Some(caller);
        c.life.last_result = None;
        c.life.lent_write_for_turn = admitted == Admit::Lend;
        c.life.lent_plan_for_turn = kid_plan;
        c.budget = kid;
        c.spent = false;
        c.warned = false;
        if kid_plan {
            c.give_act(Act::Plan);
        }
        if admitted == Admit::Lend {
            c.give_act(Act::Write);
        }
        c.life.turn_num
    }) else {
        return;
    };
    let msg = Waiting {
        text,
        blocks: Vec::new(),
        brings: None,
    };
    engine.prompt(child, msg, out);
    engine.returned(
        call_id,
        report(Status::Ok, format!("started turn {next_turn}")),
        out,
    );
}

/// Operator writing to a resting child starts a session-owned turn spent from
/// root's allowance (#1839, question 13). Result is shown to operator + notice
/// to spawning agent (starts no wake turn).
pub(crate) fn operator_continue_resting(
    engine: &mut Engine,
    child: AgentId,
    text: String,
    out: &mut Vec<Command>,
) -> Result<(), String> {
    let max_live = engine.limits.live;
    if working_children_in_session(engine) >= usize::from(max_live) {
        return Err(format!("{max_live} children work; wait for one"));
    }
    let allowance = engine.goal_prompt_fuel();
    if let Some(main) = engine.agents.get_mut(&AgentId::MAIN)
        && main.budget.fuel < 2
    {
        let add = allowance.saturating_sub(main.budget.fuel);
        let (next, ok) = budget::grant(main.budget, add);
        if ok {
            main.budget = next;
        }
    }
    let Some(root_b) = engine.agents.get(&AgentId::MAIN).map(|s| s.budget) else {
        return Err("no root agent".into());
    };
    let asked = engine.limits.child_fuel;
    let cap = root_b.fuel.saturating_sub(1);
    let (left, kid, verdict) = budget::child(root_b, asked, cap, max_live);
    if let Some(why) =
        crate::engine::allowance::unmet((verdict, kid.fuel), None, root_b.fuel, max_live)
    {
        return Err(why);
    }
    if let Some(main) = engine.agents.get_mut(&AgentId::MAIN) {
        main.budget = left;
    }
    if let Some(c) = engine.agents.get_mut(&child) {
        c.life.turn_num = c.life.turn_num.saturating_add(1);
        c.life.state = AgentState::Working;
        c.life.owner = Some(TurnOwner::Session);
        c.life.budget_owner = Some(AgentId::MAIN);
        c.life.last_result = Some(TurnResult {
            turn_num: c.life.turn_num,
            how: LifecycleHow::Settled,
            reason: None,
            said: String::new(),
            text: String::new(),
            coverage: Coverage::Unknown,
            told: false,
            told_at_req: None,
            told_via_call: None,
            operator_started: true,
        });
        c.budget = kid;
        c.spent = false;
        c.warned = false;
    }
    engine.prompt(
        child,
        Waiting {
            text,
            blocks: Vec::new(),
            brings: None,
        },
        out,
    );
    Ok(())
}
