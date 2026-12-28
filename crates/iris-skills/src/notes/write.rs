//! The tools that change notes and folders. Each call is one change: all of it, or nothing and the reason.

use super::{facts, folder_at, named, path, place, Did};
use crate::data::{known, with};
use crate::workspace::{about, missing, Access, No, Outcome};
use iris_core::actions::Args;
use iris_core::Cx;
use iris_store::notes::{self, folder, note, Sort, SortBy};
use iris_store::refusal::{Error, Refusal, Result};
use iris_store::short::Ids;
use iris_store::tags::{self, Owner};
use iris_store::workspace::{self, DraftFault, Edit, Slot, Table};
use serde_json::{json, Value};

pub(super) fn act(store: &Access, action: &str, args: &Args, cx: &mut Cx) -> Option<Outcome<Did>> {
    let on_note = |cx: &mut Cx, change: &dyn Fn(&mut Edit, &str) -> Result<Value>| {
        change_note(store, cx, args, |e| {
            let id = named(e, args, "id")?;
            let more = change(e, &id)?;
            Ok((id, more))
        })
    };
    let text = |name: &str| args.text(name).unwrap_or_default();
    Some(match action {
        "note.create" => create(store, args, cx),
        "note.append" => on_note(cx, &|e, id| note::append(e, id, text("text")).map(|()| json!({}))),
        "note.edit" => on_note(cx, &|e, id| note::replace(e, id, text("old"), text("new")).map(|()| json!({})).map_err(about("old"))),
        "note.rewrite" => on_note(cx, &|e, id| rewrite(e, id, args)),
        "note.merge" => change_note(store, cx, args, |e| merge(e, args)),
        "note.rename" => on_note(cx, &|e, id| {
            let was = notes::get(e, id)?.0.title;
            note::rename(e, id, text("title"))?;
            Ok(json!({"was": was}))
        }),
        "note.move" => on_note(cx, &|e, id| {
            let into = folder_at(e, args, "folder")?;
            let was = path(e, notes::get(e, id)?.0.folder_id.as_deref())?;
            note::move_to(e, id, into.as_deref())?;
            Ok(json!({"was": was}))
        }),
        "note.reorder" => on_note(cx, &|e, id| reorder(e, id, args)),
        "note.pin" => on_note(cx, &|e, id| note::set_pinned(e, id, args.flag("pinned").unwrap_or(true)).map(|()| json!({}))),
        "note.tag" => match tag_names(args) {
            Ok((add, remove)) => on_note(cx, &|e, id| tag(e, id, &add, &remove)),
            Err(no) => Err(no),
        },
        "note.create_folder" => create_folder(store, args, cx),
        "note.rename_folder" => change_folder(store, cx, args, |e, id| folder::rename(e, id, text("name")).map(|()| json!({}))),
        "note.move_folder" => change_folder(store, cx, args, |e, id| {
            let into = folder_at(e, args, "into")?;
            folder::move_to(e, id, into.as_deref()).map(|()| json!({}))
        })
        // that a folder would lie in itself, or beside one of its name, the store finds out at the end and in its own words
        .map_err(|no| if no.data["at"] == "folder" { no } else { no.about("into") }),
        "note.sort_folder" => change_folder(store, cx, args, |e, id| {
            let sort = Sort { by: SortBy::from_name(text("by")).unwrap_or_default(), desc: args.flag("descending").unwrap_or_default() };
            folder::set_sort(e, id, sort).map(|()| json!({"by": sort.by.name(), "descending": sort.desc}))
        }),
        _ => return None,
    })
}

/// Makes `change`, which gives the note's id and what else the result says, and names the note as it is then.
fn change_note(store: &Access, cx: &mut Cx, args: &Args, change: impl Fn(&mut Edit) -> Result<(String, Value)>) -> Outcome<Did> {
    let (title, data) = store.write_near(cx, |r| place(r, args), |e| {
        let (id, more) = change(e)?;
        let (note, _) = notes::get(e, &id)?;
        let data = with(facts(e, &Ids::of(e, Table::Note)?, &note)?, more);
        Ok((note.title, data))
    })?;
    Ok(Did::wrote("changed", title, data))
}

fn create(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Did> {
    let (title, text) = (args.text("title").unwrap_or_default(), args.text("text").unwrap_or_default());
    let inbox = if args.text("folder").is_none() { store.inbox(cx)? } else { None };
    let did = change_note(store, cx, args, |e| {
        let folder = folder_at(e, args, "folder")?.or_else(|| inbox.clone());
        Ok((note::create(e, folder.as_deref(), title, text)?, json!({})))
    })?;
    Ok(Did::wrote("added", title, did.data))
}

/// Replaces the lines from `first` to `last`, both counted from 1, and without them the whole text. What is there now the
/// model has just sent, so the result only has how many lines that makes.
fn rewrite(e: &mut Edit, id: &str, args: &Args) -> Result<Value> {
    let line = |name: &str| args.int(name).and_then(|n| usize::try_from(n).ok());
    let was = note::read(e, id, 1, 0)?.total;
    let (first, last) = (line("first").unwrap_or(1), line("last").unwrap_or(was.max(1)));
    // a `last` before `first` leaves no line to replace, which the store refuses
    let count = (last + 1).saturating_sub(first);
    let field = |error| match error {
        Error::Refused(refusal) if refusal.field() == "count" => refusal.at("last").into(),
        error => error,
    };
    let lines = note::rewrite(e, id, first, count, args.text("text").unwrap_or_default()).map_err(field)?;
    Ok(json!({"lines": lines, "lines_before": was}))
}

/// Puts the notes `ids` into the note `into`, all of their text.
fn merge(e: &mut Edit, args: &Args) -> Result<(String, Value)> {
    let into = named(e, args, "into")?;
    let known = Ids::of(e, Table::Note)?;
    let ids = args.texts("ids").iter().enumerate().map(|(at, id)| Ok(known.find(id, &format!("ids[{at}]"))?.to_string())).collect::<Result<Vec<_>>>()?;
    let titles = ids.iter().map(|id| Ok(notes::get(e, id)?.0.title)).collect::<Result<Vec<_>>>()?;
    notes::merge(e, &ids.iter().map(String::as_str).collect::<Vec<_>>(), &into)?;
    let lines = note::read(e, &into, 1, 0)?.total;
    Ok((into, json!({"merged": titles, "lines": lines})))
}

/// The manual order. In a folder that is sorted another way it is kept but not seen, and the result says so.
fn reorder(e: &mut Edit, id: &str, args: &Args) -> Result<Value> {
    let after = args.text("after").map(|_| named(e, args, "after")).transpose()?;
    note::reorder(e, id, after.as_deref().map_or(Slot::First, Slot::After))?;
    let folder = notes::get(e, id)?.0.folder_id;
    let sort = folder.as_deref().map(|folder| notes::sort_of(e, folder)).transpose()?.unwrap_or_default();
    // a draft of a part does not know who stands first elsewhere, so there the note goes to the end
    let blind = after.is_none() && matches!(e.require_known(Table::Folder, folder.as_deref()), Err(workspace::Error::Draft(DraftFault::Scope)));
    Ok(known(json!({"sorted_by": (sort.by != SortBy::Manual).then_some(sort.by.name()), "place": blind.then_some("last")})))
}

/// The tags to give and to take. A leading `#` is a way to write a tag and no part of its name; a comma would read as two.
fn tag_names(args: &Args) -> Outcome<(Vec<String>, Vec<String>)> {
    let clean = |field: &'static str| {
        let clean = |(at, name): (usize, String)| {
            let name = name.trim_start_matches('#').trim();
            let refused = name.is_empty() || name.contains(',');
            if refused { Err(No::new("text", json!({"at": format!("{field}[{at}]")}))) } else { Ok(name.to_string()) }
        };
        args.texts(field).into_iter().enumerate().map(clean).collect::<Outcome<Vec<_>>>()
    };
    let (add, remove) = (clean("add")?, clean("remove")?);
    if add.is_empty() && remove.is_empty() {
        return Err(missing("add"));
    }
    Ok((add, remove))
}

/// `new_tags` are those that nobody had before: a slip of the pen shows at once.
fn tag(e: &mut Edit, id: &str, add: &[String], remove: &[String]) -> Result<Value> {
    let mut new = Vec::new();
    for (at, name) in add.iter().enumerate() {
        if tags::find(e, name)?.is_none() {
            new.push(name);
        }
        tags::add(e, Owner::Note, id, name).map_err(about(&format!("add[{at}]")))?;
    }
    for (at, name) in remove.iter().enumerate() {
        tags::remove(e, Owner::Note, id, name).map_err(about(&format!("remove[{at}]")))?;
    }
    Ok(known(json!({"new_tags": (!new.is_empty()).then_some(new)})))
}

/// Makes the folder at a path and those above it that are missing. One that is there already is refused, so that nobody
/// reports it as new.
fn create_folder(store: &Access, args: &Args, cx: &mut Cx) -> Outcome<Did> {
    let wanted = args.text("folder").unwrap_or_default();
    let (path, created) = store.write(cx, |e| {
        let (mut at, mut created) = (None, Vec::new());
        for name in folder::parts(wanted) {
            at = Some(match folder::child(e, at.as_deref(), name)? {
                Some(id) => id,
                None => {
                    let id = folder::create(e, at.as_deref(), name, Sort::default()).map_err(about("folder"))?;
                    created.push(folder::path_of(e, &id)?);
                    id
                }
            });
        }
        let Some(id) = at else { return Err(Refusal::Invalid { field: "folder".into(), fault: None }.into()) };
        let path = folder::path_of(e, &id)?;
        if created.is_empty() {
            return Err(Refusal::NameTaken { field: "folder".into(), name: path }.into());
        }
        Ok((path, created))
    })?;
    let above = &created[..created.len() - 1];
    let data = known(json!({"folder": path, "also_created": (!above.is_empty()).then_some(above)}));
    Ok(Did::wrote("folder_added", path, data))
}

/// Changes the folder the call names. The result has its path as it is then and as it was, when that is another.
fn change_folder(store: &Access, cx: &mut Cx, args: &Args, change: impl Fn(&mut Edit, &str) -> Result<Value>) -> Outcome<Did> {
    let (path, data) = store.write_near(cx, |r| place(r, args), |e| {
        let id = folder_at(e, args, "folder")?.unwrap_or_default();
        let was = folder::path_of(e, &id)?;
        let more = change(e, &id)?;
        let path = folder::path_of(e, &id)?;
        let was = (was != path).then_some(was);
        Ok((path.clone(), with(known(json!({"folder": path, "was": was})), more)))
    })?;
    Ok(Did::wrote("folder_changed", path, data))
}
