//! An action the user must confirm, before and after the yes: first it is looked up what it is about, then it is
//! carried out on exactly that.

use super::Engine;
use crate::actions::{registry, Args, Checked, Kind};
use crate::reply::{Reply, ReplyKind};
use crate::skill::Slots;
use crate::text::Utterance;

impl Engine {
    /// Looks up what `action` is about, before the user is asked, and changes nothing. The action then carries the real
    /// names in its arguments and its [`crate::Target`]. An error is the answer to the call: nothing fits, or several
    /// things do, and there is nothing to ask the user about. An action that names no single thing, or one of the host,
    /// comes back as it is.
    pub fn resolve(&mut self, mut action: Checked, code: &str) -> Result<Checked, Box<Reply>> {
        let unhandled = || Box::new(Reply::new(ReplyKind::Unhandled, ""));
        let def = registry().get(&action.id).ok_or_else(unhandled)?;
        let Some(skill) = def.skill() else { return Ok(action) };
        let lang = self.langs.get(code).or_else(|| self.langs.get("en")).cloned().ok_or_else(unhandled)?;
        let index = self.skills.iter().position(|r| r.manifest.id == skill).ok_or_else(unhandled)?;
        if self.pending.is_some() || !def.need.iter().all(|c| self.host.has(*c)) {
            return Err(unhandled());
        }
        let mut found = None;
        let refused = self.run_with(index, &action.id, &Utterance::new("", &lang), Slots::default(), &lang, serde_json::Value::Null, |skill, cx| match skill.resolve(&action.id, &Args(&action.args), cx)? {
            Ok(target) => {
                found = Some(target);
                None
            }
            Err(reply) => Some(*reply),
        });
        if let Some(reply) = refused {
            return Err(Box::new(reply));
        }
        if let Some(target) = found {
            // the short id has done its work: from here on the full key counts
            for spec in def.args.iter().filter(|a| a.kind == Kind::Id) {
                action.args.remove(&spec.name);
            }
            action.args.extend(target.args.clone());
            action.target = Some(target);
        }
        Ok(action)
    }

    /// [`Engine::execute`] for an action that may have been resolved: it then concerns its target and nothing else.
    pub fn execute_checked(&mut self, action: &Checked, code: &str, confirmed: bool) -> Reply {
        self.target = action.target.as_ref().map(|t| t.keys.clone());
        let reply = self.execute(&action.id, &action.args, code, confirmed);
        self.target = None;
        reply
    }
}
