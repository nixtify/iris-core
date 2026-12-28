//! Tags, which notes and lists share: looking at them and tidying them up, by the tools of the module `tag`. A note gets
//! its tags with `note.tag`, an item of a list with `list.update_item`.

use crate::data::known;
use crate::workspace::{about, count, missing, Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::{Cx, Reply, Skill, Target};
use iris_store::refusal::{Refusal, Result as Refusable};
use iris_store::tags::{self, Owner, Usage};
use iris_store::text::fold_name;
use iris_store::workspace::{Edit, Reader};
use iris_store::Workspace;
use serde_json::{json, Value};
use std::sync::Arc;

/// How many tags one answer lists.
const SHOWN: usize = 50;

/// Without a workspace every request is answered with `unavailable`.
#[derive(Default)]
pub struct Tags(Access);

impl Tags {
    pub fn over(workspace: Arc<Workspace>) -> Self {
        Self(Access(Some(workspace)))
    }
}

impl Skill for Tags {
    fn manifest(&self) -> &'static str {
        include_str!("../data/tags/skill.toml")
    }

    fn language(&self, code: &str) -> Option<&'static str> {
        match code {
            "de" => Some(include_str!("../data/tags/de.toml")),
            "en" => Some(include_str!("../data/tags/en.toml")),
            _ => None,
        }
    }

    fn handle(&self, _intent: &str, _cx: &mut Cx) -> Option<Reply> {
        None
    }

    fn act(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Reply> {
        let done = match action {
            "tag.list" => list(&self.0, args, cx).map(|data| (String::new(), data)),
            "tag.rename" => rename(&self.0, args, cx),
            "tag.delete" => delete(&self.0, args, cx),
            _ => return None,
        };
        Some(done.map_or_else(|no| no.reply(cx), |(said, data)| Reply::done(said).with_data(data)))
    }

    /// The question names every tag with how many carry it.
    fn resolve(&self, action: &str, args: &Args, cx: &mut Cx) -> Option<Result<Target, Box<Reply>>> {
        let named = (action == "tag.delete").then(|| self.0.read(cx, |r| named(r, &args.texts("tags"))))?;
        let target = |found: Vec<Usage>| {
            let names: Vec<&str> = found.iter().map(|usage| usage.tag.name.as_str()).collect();
            Target::new(found.iter().map(key).collect(), json!({"tags": names}), json!({"used": found.iter().map(facts).collect::<Vec<_>>()}))
        };
        Some(named.map(target).map_err(|no| Box::new(no.reply(cx))))
    }
}

/// The tags a call gives to a note or an item and takes from it.
pub(crate) struct Tagging {
    add: Vec<String>,
    remove: Vec<String>,
    /// What the call names the two.
    fields: (&'static str, &'static str),
}

impl Tagging {
    /// A leading `#` is a way to write a tag and no part of its name; a comma would read as two.
    pub fn of(args: &Args, add: &'static str, remove: &'static str) -> Outcome<Self> {
        let names = |field: &'static str| {
            let clean = |(at, name): (usize, String)| {
                let name = bare(&name);
                let refused = name.is_empty() || name.contains(',');
                if refused { Err(No::new("text", json!({"at": format!("{field}[{at}]")}))) } else { Ok(name.to_string()) }
            };
            args.texts(field).into_iter().enumerate().map(clean).collect::<Outcome<Vec<_>>>()
        };
        Ok(Self { add: names(add)?, remove: names(remove)?, fields: (add, remove) })
    }

    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }

    /// `new_tags` are those that nobody had before: a slip of the pen shows at once.
    pub fn carry_out(&self, e: &mut Edit, owner: Owner, id: &str) -> Refusable<Value> {
        let mut new = Vec::new();
        for (at, name) in self.add.iter().enumerate() {
            if tags::find(e, name)?.is_none() {
                new.push(name);
            }
            tags::add(e, owner, id, name).map_err(about(&format!("{}[{at}]", self.fields.0)))?;
        }
        for (at, name) in self.remove.iter().enumerate() {
            tags::remove(e, owner, id, name).map_err(about(&format!("{}[{at}]", self.fields.1)))?;
        }
        Ok(known(json!({"new_tags": (!new.is_empty()).then_some(new)})))
    }
}

/// A tag and what carries it. Nothing is said of what is zero, except when nothing carries it at all.
fn facts(usage: &Usage) -> Value {
    let Usage { tag, notes, tasks } = usage;
    let color = (!tag.color.is_empty()).then_some(&tag.color);
    known(json!({"tag": tag.name, "color": color, "notes": (*notes > 0 || *tasks == 0).then_some(notes), "items": (*tasks > 0).then_some(tasks)}))
}

/// What the yes is held to: the tag under its name, on as many notes and items as the question said.
fn key(usage: &Usage) -> String {
    json!([usage.tag.id, usage.tag.name, usage.notes, usage.tasks]).to_string()
}

fn list(store: &Access, args: &Args, cx: &Cx) -> Outcome<Value> {
    let mut tags = store.read(cx, tags::usage)?;
    if args.flag("unused") == Some(true) {
        tags.retain(|usage| usage.notes + usage.tasks == 0);
    }
    let shown: Vec<Value> = tags.iter().skip(count(args, "skip", 0)).take(SHOWN).map(facts).collect();
    let more = tags.len().saturating_sub(count(args, "skip", 0) + shown.len());
    Ok(known(json!({"tags": shown, "more": (more > 0).then_some(more)})))
}

/// The tags with these names, each once.
fn named(r: &Reader, names: &[String]) -> Refusable<Vec<Usage>> {
    let all = tags::usage(r)?;
    let mut found: Vec<Usage> = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let name = bare(name);
        let folded = fold_name(name);
        let usage = all.iter().find(|usage| fold_name(&usage.tag.name) == folded);
        let usage = usage.ok_or_else(|| Refusal::NotFound { field: format!("tags[{at}]"), value: name.into() })?;
        if !found.contains(usage) {
            found.push(usage.clone());
        }
    }
    Ok(found)
}

/// A leading `#` is a way to write a tag and no part of its name.
pub(crate) fn bare(name: &str) -> &str {
    name.trim_start_matches('#').trim()
}

/// A new name, a new colour or both.
fn rename(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<(String, Value)> {
    let (tag, name) = (bare(args.text("tag").unwrap_or_default()), args.text("name").map(bare));
    let color = args.text("color").map(crate::data::color);
    if name.or(color).is_none() {
        return Err(missing("name"));
    }
    if name.is_some_and(|name| name.is_empty() || name.contains(',')) {
        return Err(No::new("text", json!({"at": "name"})));
    }
    let (merged, usage) = store.write(cx, |e| {
        let old = find(e, tag, "tag")?;
        // the same tag under another spelling of its name is no second one
        let other = name.map(|name| tags::find(e, name)).transpose()?.flatten().filter(|other| other.id != old);
        match (&other, name) {
            (Some(other), _) if args.flag("merge") == Some(true) => tags::merge(e, &old, &other.id)?,
            (Some(other), _) => return Err(Refusal::NameTaken { field: "name".into(), name: other.name.clone() }.into()),
            (None, Some(name)) => tags::rename(e, &old, name).map_err(about("name"))?,
            (None, None) => {}
        }
        let now = other.as_ref().map_or(old, |other| other.id.clone());
        if let Some(color) = color {
            tags::set_color(e, &now, color)?;
        }
        let usage = tags::usage(e)?.into_iter().find(|usage| usage.tag.id == now);
        Ok((other.is_some(), usage.ok_or_else(|| Refusal::NotFound { field: "tag".into(), value: tag.into() })?))
    })?;
    let was = (usage.tag.name != tag).then_some(tag);
    let data = crate::data::with(facts(&usage), json!({"was": was, "merged": merged.then_some(true)}));
    let said = if merged { "merged" } else if name.is_some() { "renamed" } else { "colored" };
    Ok((cx.msg(said, &[("title", &usage.tag.name)]), data))
}

fn find(e: &Edit, name: &str, field: &str) -> Refusable<String> {
    let tag = tags::find(e, name)?.ok_or_else(|| Refusal::NotFound { field: field.into(), value: name.into() })?;
    Ok(tag.id)
}

fn delete(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<(String, Value)> {
    let target = cx.target().map(<[String]>::to_vec);
    let gone = store.write(cx, |e| {
        let found = named(e, &args.texts("tags"))?;
        if target.as_ref().is_some_and(|keys| !found.iter().map(key).eq(keys.iter().cloned())) {
            return Ok(None);
        }
        found.iter().try_for_each(|usage| tags::delete(e, &usage.tag.id))?;
        Ok(Some(found))
    })?;
    let gone = gone.ok_or_else(|| No::new("changed", json!({})))?;
    let names = gone.iter().map(|usage| usage.tag.name.as_str()).collect::<Vec<_>>().join(", ");
    Ok((cx.msg("removed", &[("title", &names)]), json!({"tags": gone.iter().map(facts).collect::<Vec<_>>()})))
}
