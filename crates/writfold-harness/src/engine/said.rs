//! What a consult says besides the call: at a stop the turn's last text, at
//! a prompt the prompt, at a child's return the text it handed back.
use crate::site::Site;

/// The text the site's consult carries, if its kind has one.
pub(super) fn of(
    site: Site,
    last_text: &str,
    prompt: Option<&String>,
    held_said: Option<String>,
) -> Option<String> {
    match site {
        Site::Stop => Some(last_text.to_owned()),
        Site::PromptSubmit => prompt.cloned(),
        Site::SubagentReturn => held_said,
        Site::SessionStart
        | Site::ModelRequest
        | Site::SkillLoad
        | Site::PlanChange
        | Site::PreTool
        | Site::PostTool
        | Site::SubagentStart
        | Site::MailSend
        | Site::MailDeliver
        | Site::PreCompact
        | Site::PostCompact
        | Site::Deliver
        | Site::Publish
        | Site::SessionEnd => None,
    }
}
