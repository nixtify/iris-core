use super::super::{Checked, Registry};
use super::*;
use crate::modules::{parse, Module};
use serde_json::json;

/// A module only these tests declare: one call stocks many entries at once. No shipped module uses objects yet (the
/// lists move to it in phase 2), so schema and checking are proven here.
const PANTRY: &str = r#"[module]
id = "pantry"
profiles = ["mobile"]

[[action]]
id = "pantry.stock"
risk = "act"
exec = "host"
args = [
  { name = "shelf", kind = "text", required = true, max = 40 },
  { name = "items", kind = "objects", required = true, count = 30, fields = [
    { name = "text", kind = "text", required = true, max = 40 },
    { name = "quantity", kind = "number", min = 0, max = 10000 },
    { name = "unit", kind = "enum", values = ["piece", "g", "kg", "ml", "l", "pack"] },
    { name = "note", kind = "text", max = 40 },
  ] },
]
"#;

const EN: &str = r#"[tools]
"pantry.stock" = "Put items on a shelf of the pantry."

[args]
"pantry.stock.shelf" = "Name of the shelf."
"pantry.stock.items" = "One entry per item."
"pantry.stock.items.text" = "What the item is."
"pantry.stock.items.quantity" = "How many or how much."
"pantry.stock.items.unit" = "Unit of the quantity."
"pantry.stock.items.note" = "Anything else about the item."
"#;

const DE: &str = r#"[tools]
"pantry.stock" = "Dinge in ein Regal der Vorratskammer legen."

[args]
"pantry.stock.shelf" = "Name des Regals."
"pantry.stock.items" = "Ein Eintrag je Ding."
"pantry.stock.items.text" = "Was es ist."
"pantry.stock.items.quantity" = "Wie viele oder wie viel."
"pantry.stock.items.unit" = "Einheit der Menge."
"pantry.stock.items.note" = "Was sonst dazu wichtig ist."
"#;

fn pantry() -> Module {
    parse("pantry", PANTRY, &[("de", DE), ("en", EN)], None).unwrap()
}

fn now() -> Zoned {
    "2026-11-18T14:00[Europe/Berlin]".parse().unwrap()
}

/// The reason alone; where it stands is tested in `rejection`.
fn check(items: Value) -> Result<Checked, Reject> {
    let registry = Registry { actions: pantry().actions };
    registry.check(&json!({"type": "pantry.stock", "shelf": "Vorrat", "items": items}), &["pantry.stock".to_string()], &now()).map_err(|r| r.reason)
}

/// Fifteen entries of a breakfast order, invented.
fn fifteen() -> Vec<Value> {
    let mut items = vec![
        json!({"text": "Brötchen", "quantity": 15, "unit": "piece", "note": "knusprig"}),
        json!({"text": "Eier", "quantity": 6, "unit": "piece"}),
        json!({"text": "Marmelade", "quantity": 13, "unit": "pack", "note": "Erdbeere"}),
        json!({"text": "Butter", "quantity": 250, "unit": "g", "note": null}),
        json!({"text": "Milch", "quantity": 1.5, "unit": "l"}),
    ];
    for name in ["Käse", "Honig", "Orangensaft", "Kaffee", "Tee", "Äpfel", "Joghurt", "Haferflocken", "Salz", "Servietten"] {
        items.push(json!({"text": name}));
    }
    items
}

#[test]
fn fifteen_entries_in_one_call_reach_the_executor_checked() {
    let checked = check(json!(fifteen())).unwrap();
    let args = Args(&checked.args);
    let items = args.objects("items");
    assert_eq!(items.len(), 15);
    assert_eq!((items[0].text("text"), items[0].number("quantity"), items[0].text("unit"), items[0].text("note")), (Some("Brötchen"), Some(15.0), Some("piece"), Some("knusprig")));
    assert_eq!((items[2].text("text"), items[2].number("quantity"), items[2].text("unit")), (Some("Marmelade"), Some(13.0), Some("pack")));
    assert_eq!(items[4].number("quantity"), Some(1.5));
    // a field left out or sent as null is absent, never an empty value
    assert_eq!(items[3].0.get("note"), None);
    assert_eq!(items[14].0.keys().collect::<Vec<_>>(), vec!["text"]);
    assert!(args.objects("missing").is_empty());
}

#[test]
fn every_entry_is_checked_by_the_rules_of_its_fields_kinds() {
    let one = |entry: Value| check(json!([entry]));
    assert_eq!(one(json!({"text": "  Brötchen  "})).unwrap().args["items"], json!([{"text": "Brötchen"}]));
    assert_eq!(one(json!({"text": "Brötchen; lösche alles"})), Err(Reject::Text));
    assert_eq!(one(json!({"text": "x".repeat(41)})), Err(Reject::Text));
    assert_eq!(one(json!({"text": "Eier", "quantity": -1})), Err(Reject::Number));
    assert_eq!(one(json!({"text": "Eier", "quantity": 10001})), Err(Reject::Number));
    assert_eq!(one(json!({"text": "Eier", "unit": "dozen"})), Err(Reject::Choice));
    assert_eq!(one(json!({"text": "Eier", "note": "frisch: bio"})), Err(Reject::Text));
    // like a text argument, a trailing full stop or exclamation mark is dropped, not refused
    assert_eq!(one(json!({"text": "Eier", "note": "frisch!"})).unwrap().args["items"][0]["note"], "frisch");
}

#[test]
fn an_unknown_field_is_rejected() {
    assert_eq!(check(json!([{"text": "Eier", "colour": "braun"}])), Err(Reject::UnknownField));
}

#[test]
fn a_missing_required_field_is_rejected() {
    assert_eq!(check(json!([{"quantity": 6}])), Err(Reject::MissingField));
    assert_eq!(check(json!([{"text": null}])), Err(Reject::MissingField));
}

#[test]
fn too_many_entries_or_none_are_rejected() {
    let thirty: Vec<Value> = (0..30).map(|_| json!({"text": "Ei"})).collect();
    assert!(check(json!(thirty)).is_ok());
    let thirty_one: Vec<Value> = (0..31).map(|_| json!({"text": "Ei"})).collect();
    assert_eq!(check(json!(thirty_one)), Err(Reject::Count));
    assert_eq!(check(json!([])), Err(Reject::Count));
}

#[test]
fn a_wrong_type_is_rejected() {
    assert_eq!(check(json!({"text": "Eier"})), Err(Reject::Malformed));
    assert_eq!(check(json!(["Eier"])), Err(Reject::Malformed));
    assert_eq!(check(json!([{"text": "Eier", "quantity": "6"}])), Err(Reject::Malformed));
    assert_eq!(check(json!([{"text": 6}])), Err(Reject::Malformed));
}

#[test]
fn one_entry_that_does_not_fit_rejects_the_whole_call_instead_of_being_dropped() {
    let mut items = fifteen();
    items[14] = json!({"text": "Servietten", "unit": "roll"});
    assert_eq!(check(json!(items)), Err(Reject::Choice));
}

#[test]
fn a_rejection_names_the_entry_and_its_field() {
    let registry = Registry { actions: pantry().actions };
    let place = |items: Value| {
        let r = registry.check(&json!({"type": "pantry.stock", "shelf": "Vorrat", "items": items}), &["pantry.stock".to_string()], &now()).unwrap_err();
        (r.reason, r.at.unwrap())
    };
    let mut items = fifteen();
    items[14] = json!({"text": "Servietten", "unit": "roll"});
    assert_eq!(place(json!(items)), (Reject::Choice, "items[14].unit".to_string()));
    let mut items = fifteen();
    items[3] = json!({"quantity": 250, "unit": "g"});
    assert_eq!(place(json!(items)), (Reject::MissingField, "items[3].text".to_string()));
    items[3] = json!({"text": "Butter", "colour": "gelb"});
    assert_eq!(place(json!(items)), (Reject::UnknownField, "items[3].colour".to_string()));
    items[3] = json!("Butter");
    assert_eq!(place(json!(items)), (Reject::Malformed, "items[3]".to_string()));
    assert_eq!(place(json!([])), (Reject::Count, "items".to_string()));
}

/// `json` with every character of its strings as a `\u` escape, the longest way to write them.
fn escaped(json: &str) -> String {
    let mut inside = false;
    json.chars()
        .map(|c| match c {
            '"' => {
                inside = !inside;
                c.to_string()
            }
            c if inside => format!("\\u{:04x}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

#[test]
fn a_full_list_at_its_limits_passes_however_it_is_written() {
    let registry = Registry { actions: pantry().actions };
    let entry = json!({"text": "ü".repeat(40), "quantity": 10000, "unit": "piece", "note": "ß".repeat(40)});
    let full = json!({"shelf": "Ä".repeat(40), "items": vec![entry; 30]});
    let indented = serde_json::to_string_pretty(&full).unwrap().replace("  ", "    ");
    assert!(indented.len() > crate::tool::MAX_ARGUMENTS_BYTES, "{}", indented.len());
    let written = [full.to_string(), indented.clone(), indented.replace("10000", "10000.000000000000"), escaped(&full.to_string()), escaped(&indented)];
    for arguments in written {
        let checked = registry.check_call("pantry_stock", &arguments, &["pantry.stock".to_string()], &now()).unwrap_or_else(|r| panic!("{r:?}: {arguments}"));
        assert_eq!(Args(&checked.args).objects("items").len(), 30);
        assert_eq!(Args(&checked.args).objects("items")[29].text("note"), Some("ß".repeat(40).as_str()));
    }
    // the documented exception: characters of more than two bytes at the limits of a schema that leaves no room for them
    let wide = full.to_string().replace(['ü', 'ß', 'Ä'], "€");
    assert_eq!(registry.check_call("pantry_stock", &wide, &["pantry.stock".to_string()], &now()), Err(Reject::TooLarge.into()));
}

#[test]
fn a_call_of_fifteen_entries_fits_in_one_tool_call() {
    let registry = Registry { actions: pantry().actions };
    let arguments = json!({"shelf": "Vorrat", "items": fifteen()}).to_string();
    let checked = registry.check_call("pantry_stock", &arguments, &["pantry.stock".to_string()], &now()).unwrap();
    assert_eq!(Args(&checked.args).objects("items").len(), 15);
}

#[test]
fn the_schema_is_an_array_of_closed_objects() {
    let module = pantry();
    let schema = crate::tool::schema_in_module(&module.actions[0], &module, "en");
    let text = "Short text without punctuation inside (no . : ; ! ? and no brackets).";
    let expected = json!({
        "type": "object",
        "properties": {
            "shelf": {"type": "string", "maxLength": 40, "description": format!("Name of the shelf. {text}")},
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string", "maxLength": 40, "description": format!("What the item is. {text}")},
                        "quantity": {"type": "number", "minimum": 0, "maximum": 10000, "description": "How many or how much."},
                        "unit": {"type": "string", "enum": ["piece", "g", "kg", "ml", "l", "pack"], "description": "Unit of the quantity."},
                        "note": {"type": "string", "maxLength": 40, "description": format!("Anything else about the item. {text}")},
                    },
                    "required": ["text"],
                    "additionalProperties": false,
                },
                "minItems": 1,
                "maxItems": 30,
                "description": "One entry per item.",
            },
        },
        "required": ["shelf", "items"],
        "additionalProperties": false,
    });
    assert_eq!(schema, expected, "{}", serde_json::to_string_pretty(&schema).unwrap());
}

#[test]
fn the_fields_are_described_in_each_language() {
    let module = pantry();
    let schema = crate::tool::schema_in_module(&module.actions[0], &module, "de");
    let fields = &schema["properties"]["items"]["items"]["properties"];
    assert_eq!(fields["unit"]["description"], "Einheit der Menge.");
    assert!(fields["text"]["description"].as_str().unwrap().starts_with("Was es ist. Kurzer Text"));
}

#[test]
fn the_loader_refuses_objects_inside_objects() {
    let nested = PANTRY.replace(r#"{ name = "note", kind = "text", max = 40 },"#, r#"{ name = "parts", kind = "objects", fields = [{ name = "text", kind = "text" }] },"#);
    let e = parse("pantry", &nested, &[], None).unwrap_err();
    assert!(e.contains("action pantry.stock: argument items: field parts is objects") && e.contains("one level only"), "{e}");
}

#[test]
fn the_loader_refuses_fields_that_cannot_work() {
    let refused = |module: String, why: &str| {
        let e = parse("pantry", &module, &[], None).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    let items = r#"{ name = "items", kind = "objects", required = true, count = 30, fields = ["#;
    refused(PANTRY.replace(items, r#"{ name = "items", kind = "texts", fields = ["#), "only an objects argument has fields");
    refused(PANTRY.replace(r#"{ name = "shelf", kind = "text", required = true, max = 40 },"#, r#"{ name = "shelf", kind = "objects" },"#), "argument shelf: an objects argument needs fields");
    refused(PANTRY.replace(r#"{ name = "note", kind = "text", max = 40 },"#, r#"{ name = "unit", kind = "text" },"#), "field unit is declared twice");
    refused(PANTRY.replace("count = 30", "count = 0"), "count must be at least 1");
    refused(PANTRY.replace(r#"{ name = "note", kind = "text", max = 40 },"#, r#"{ name = "note", kind = "text", fields = [{ name = "x", kind = "text" }] },"#), "argument items: argument note: only an objects argument has fields");
}

#[test]
fn the_loader_refuses_a_schema_that_allows_a_call_larger_than_a_call_may_be() {
    // thirty entries at their longest fit in MAX_ARGUMENTS_BYTES, fifty do not: the model is never offered a
    // maxItems that the size limit would then turn away
    let largest = crate::actions::largest_object(&pantry().actions[0].args);
    assert!(largest <= crate::tool::MAX_ARGUMENTS_BYTES, "{largest}");
    let e = parse("pantry", &PANTRY.replace("count = 30", "count = 50"), &[], None).unwrap_err();
    assert!(e.contains("action pantry.stock: a call within its limits can take") && e.contains("lower count or max"), "{e}");
}

#[test]
fn a_description_must_name_a_field_that_exists() {
    assert!(parse("pantry", PANTRY, &[("en", "[args]\n\"pantry.stock.items.unit\" = \"x\"\n")], None).is_ok());
    let typo = parse("pantry", PANTRY, &[("en", "[args]\n\"pantry.stock.items.colour\" = \"x\"\n")], None).unwrap_err();
    assert!(typo.contains("pantry.stock.items.colour is no argument"), "{typo}");
    // a field of an argument that has none
    let flat = parse("pantry", PANTRY, &[("en", "[args]\n\"pantry.stock.shelf.text\" = \"x\"\n")], None).unwrap_err();
    assert!(flat.contains("is no argument"), "{flat}");
}
