//! Answering a notification of another app: who gets the answer, the user's yes, and handing it over.

use super::{cut, from, notices, raw_tail, sender, NAME_CHARS};
use crate::{choice, data};
use iris_core::actions::Args;
use iris_core::{Cx, HostError, Notice, Reply, Target};
use serde_json::{json, Value};

/// How many notifications are offered at once, and how much of a text tells two alike apart.
const OFFERED: usize = 20;
const TEXT_CHARS: usize = 60;

/// "Antworte Alex …" as a sentence: the dialog asks which conversation is meant and whether to send.
pub(super) fn start(cx: &mut Cx) -> Reply {
    let app = from(cx);
    let message = raw_tail(cx, "message").unwrap_or_else(|| cx.slots.get("message").map(|r| cx.utt.orig_where(r, |_| true)).unwrap_or_default());
    start_reply_to(cx, &app, &message)
}

/// Answers a notification (of the app or conversation named `app`, or any): asks which when several fit and always asks
/// for a yes before anything is sent.
fn start_reply_to(cx: &mut Cx, app: &str, message: &str) -> Reply {
    let message = message.to_string();
    let app = app.to_string();
    let candidates: Vec<Notice> = match notices(cx, &app) {
        Ok(list) => list.into_iter().filter(|n| n.can_reply).take(OFFERED).collect(),
        Err(reply) => return *reply,
    };
    match candidates.len() {
        0 => Reply::failed(cx.msg("no_reply_target", &[])).with_error("not_found", json!({})),
        1 => ask_confirm(cx, &candidates[0], &message),
        _ => {
            let labels: Vec<String> = candidates.iter().enumerate().map(|(i, n)| format!("{}. {}", i + 1, sender(n))).collect();
            let choices: Vec<&str> = candidates.iter().map(sender).collect();
            let data = json!({ "choices": choices });
            cx.ask("reply.pick", json!({ "message": message, "notices": candidates }));
            Reply::question(format!("{}\n{}", cx.msg("which_conversation", &[]), labels.join("\n"))).with_error("ambiguous", data)
        }
    }
}

/// The typed action: who is meant is settled by `id` or `from`, never by a question of the skill's own.
pub(super) fn act(args: &Args, cx: &mut Cx) -> Option<Reply> {
    let message = args.text("message")?;
    Some(match addressee(cx, args) {
        Ok(notice) => ask_confirm(cx, &notice, message),
        Err(reply) => *reply,
    })
}

/// Who the user is asked about before the reply is sent.
pub(super) fn resolve(args: &Args, cx: &Cx) -> Result<Target, Box<Reply>> {
    addressee(cx, args).map(|n| Target::new(vec![n.key.clone()], json!({"from": sender(&n)}), json!({"app": n.app})))
}

/// The notification a typed reply goes to: the one the user confirmed, as long as it is from the same sender.
/// Otherwise the one with the `id`, whatever name stands beside it, and without an `id` the only one from `from`, where
/// a sender of exactly that name goes before those whose name or app only contains it.
fn addressee(cx: &Cx, args: &Args) -> Result<Notice, Box<Reply>> {
    let (id, from) = (args.text("id"), args.text("from").unwrap_or_default());
    if let Some(confirmed) = cx.target() {
        let mut open = notices(cx, "")?;
        open.retain(|n| n.can_reply);
        let same = open.iter().find(|n| confirmed == std::slice::from_ref(&n.key) && sender(n) == from);
        return same.cloned().ok_or_else(|| nobody(cx, choices(&open, &open)));
    }
    let mut found = notices(cx, if id.is_some() { "" } else { from })?;
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    // an app is no sender: its name means all its conversations, also beside a notification that is titled like the app
    let exact = |n: &Notice| same(&n.title, from) && !same(&n.title, &n.app);
    if id.is_none() && !from.is_empty() && found.iter().any(exact) {
        found.retain(exact);
    }
    // only now: an exact sender who cannot be answered is not replaced by one with a similar name
    found.retain(|n| n.can_reply);
    let named: Vec<Notice> = match id {
        Some(id) => choice::named(&found, |n| &n.key, id).into_iter().cloned().collect(),
        None => found.clone(),
    };
    match named.as_slice() {
        [one] => Ok(one.clone()),
        [] => {
            let offered = if id.is_some() { choices(&found, &found) } else { json!({}) };
            Err(nobody(cx, offered))
        }
        several => {
            // an id is looked up among all conversations, so it must be the only one there and not just among those offered
            let mut open = if from.is_empty() { found.clone() } else { notices(cx, "")? };
            open.retain(|n| n.can_reply);
            Err(Box::new(Reply::failed(cx.lang.messages.get("action_unclear", &[])).with_error("ambiguous", choices(several, &open))))
        }
    }
}

fn nobody(cx: &Cx, offered: Value) -> Box<Reply> {
    Box::new(Reply::failed(cx.msg("no_reply_target", &[])).with_error("not_found", offered))
}

/// The notifications the model can choose from, each with the `id` that names it among the `open` ones. Where sender and
/// app are the same as another's, the beginning of the text tells them apart.
fn choices(notices: &[Notice], open: &[Notice]) -> Value {
    let from = |n: &Notice| cut(sender(n), NAME_CHARS);
    let choice = |n: &Notice| {
        let alike = notices.iter().filter(|o| from(o) == from(n) && o.app == n.app).count() > 1;
        let text = (alike && !n.text.is_empty()).then(|| cut(&n.text, TEXT_CHARS));
        data::known(json!({"id": choice::id(&n.key, open.iter().map(|o| o.key.as_str())), "from": from(n), "app": n.app, "text": text}))
    };
    let more = notices.len().saturating_sub(OFFERED);
    data::known(json!({"choices": notices.iter().take(OFFERED).map(choice).collect::<Vec<_>>(), "more": (more > 0).then_some(more)}))
}

fn ask_confirm(cx: &mut Cx, notice: &Notice, message: &str) -> Reply {
    // the user already confirmed this message before the assistant called the tool
    let to = sender(notice);
    if cx.confirmed() {
        return send_reply(cx, &notice.key, to, message);
    }
    cx.ask("reply.confirm", json!({ "message": message, "key": notice.key, "to": to }));
    Reply::question(cx.msg("confirm_reply", &[("to", to), ("message", message)])).with_error("needs_confirmation", json!({ "to": to }))
}

pub(super) fn pick(cx: &mut Cx) -> Reply {
    let notices: Vec<Notice> = serde_json::from_value(cx.state["notices"].clone()).unwrap_or_default();
    let message = cx.state["message"].as_str().unwrap_or_default().to_string();
    let words = cx.utt.norms();
    let chosen = (0..words.len()).find_map(|i| cx.lang.number_at(&words, i).map(|(n, _)| n)).and_then(|n| usize::try_from(n - 1).ok()).and_then(|i| notices.get(i).cloned());
    match chosen {
        Some(n) => ask_confirm(cx, &n, &message),
        None => {
            let state = cx.state.clone();
            cx.ask("reply.pick", state);
            Reply::question(cx.msg("pick_number", &[]))
        }
    }
}

/// `None` when the answer is neither yes nor no: then it is a new request, and the question is dropped.
pub(super) fn confirm(cx: &mut Cx) -> Option<Reply> {
    if cx.lang.dialog.is_no(&cx.utt.norm) {
        return Some(Reply::done(cx.lang.messages.get("cancelled", &[])));
    }
    if !cx.lang.dialog.is_yes(&cx.utt.norm) {
        return None;
    }
    let key = cx.state["key"].as_str().unwrap_or_default().to_string();
    let to = cx.state["to"].as_str().unwrap_or_default().to_string();
    let message = cx.state["message"].as_str().unwrap_or_default().to_string();
    Some(send_reply(cx, &key, &to, &message))
}

/// Hands `message` to the app of the notification `key` from `to`; whether it arrives, that app alone knows.
fn send_reply(cx: &mut Cx, key: &str, to: &str, message: &str) -> Reply {
    match cx.host.reply_to(key, message) {
        Ok(()) => {
            cx.lasting("notification.reply", json!({"to": to}));
            Reply::done(cx.msg("replied", &[])).with_data(json!({"to": to, "confirmed": false}))
        }
        Err(HostError::Unavailable) => Reply::failed(cx.msg("reply_gone", &[])).with_error("not_found", json!({"to": to})),
        Err(error) => Reply::failed(cx.msg("reply_failed", &[])).with_error(data::host_error(&error), json!({"to": to})),
    }
}
