//! The kinds for content, `line`, `lines` and `markdown`, and `id`, with a module that only these tests declare: its limits
//! are small and stay when a real one changes.

use super::super::{Args, Checked, Registry};
use super::*;
use crate::modules::{parse, Module};
use crate::tool::MAX_ARGUMENTS_BYTES;

const JOURNAL: &str = r#"[module]
id = "journal"
profiles = ["mobile"]

[[action]]
id = "journal.write"
risk = "act"
exec = "host"
args = [
  { name = "title", kind = "line", required = true, max = 20 },
  { name = "body", kind = "markdown", max_bytes = 6144 },
  { name = "id", kind = "id" },
  { name = "tags", kind = "lines", max = 10, count = 3 },
]
"#;

fn journal() -> Module {
    parse("journal", JOURNAL, &[("en", "[args]\n\"journal.write.title\" = \"The title.\"\n")], None).unwrap()
}

fn write(arguments: &Value) -> Result<Checked, Rejection> {
    let registry = Registry { actions: journal().actions };
    let now = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    registry.check_call("journal_write", &arguments.to_string(), &["journal.write".to_string()], &now)
}

fn title(title: &str) -> Result<String, Rejection> {
    write(&json!({"title": title})).map(|c| Args(&c.args).text("title").unwrap().to_string())
}

fn body(body: &str) -> Result<String, Rejection> {
    write(&json!({"title": "x", "body": body})).map(|c| Args(&c.args).text("body").unwrap().to_string())
}

fn at(reason: Reject, at: &str) -> Rejection {
    Rejection { reason, at: Some(at.to_string()) }
}

#[test]
fn a_line_keeps_its_punctuation() {
    for t in ["Was? Wann", "S. 12: [neu]; \"ja\"!", "Ende.", "👩‍👩‍👧 Ausflug"] {
        assert_eq!(title(t).unwrap(), t);
    }
    assert_eq!(title("  Was?  Wann \n").unwrap(), "Was?  Wann");
}

#[test]
fn a_line_is_one_line_with_something_in_it() {
    for t in ["", "  \n ", "eins\nzwei", "eins\r\nzwei", "eins\tzwei", "eins\u{2028}zwei", "eins\u{2029}zwei", "a\u{7}b", "a\u{85}b"] {
        assert_eq!(title(t), Err(at(Reject::Text, "title")), "{t:?}");
    }
}

#[test]
fn a_line_is_measured_in_characters() {
    assert!(title(&"ü".repeat(20)).is_ok());
    assert_eq!(title(&"ü".repeat(21)), Err(at(Reject::Text, "title")));
}

#[test]
fn an_id_is_one_word() {
    let id = |id: &str| write(&json!({"title": "x", "id": id})).map(|c| Args(&c.args).text("id").unwrap().to_string());
    assert_eq!(id(" k7m2 ").unwrap(), "k7m2");
    // something else than an id passes: the executor finds nothing with it and says what there is
    assert_eq!(id("Zahnarzt").unwrap(), "Zahnarzt");
    for t in ["", " ", "k7 m2", "k7\nm2", &"k".repeat(17)] {
        assert_eq!(id(t), Err(at(Reject::Text, "id")), "{t:?}");
    }
    assert_eq!(write(&json!({"title": "x", "id": 4711})), Err(at(Reject::Malformed, "id")));
}

#[test]
fn lines_are_lines_one_by_one() {
    let tags = |tags: Value| write(&json!({"title": "x", "tags": tags})).map(|c| c.args["tags"].clone());
    // punctuation stays, white space around a name goes; the same name twice is for the executor to understand
    assert_eq!(tags(json!([" C++ ", "#laden", "Was?"])).unwrap(), json!(["C++", "#laden", "Was?"]));
    assert_eq!(tags(json!(["ü".repeat(10)])).unwrap(), json!(["ü".repeat(10)]));
    assert_eq!(tags(json!(["a", "ü".repeat(11)])), Err(at(Reject::Text, "tags[1]")));
    assert_eq!(tags(json!(["a", "b", " "])), Err(at(Reject::Text, "tags[2]")));
    assert_eq!(tags(json!(["eins\nzwei"])), Err(at(Reject::Text, "tags[0]")));
    assert_eq!(tags(json!(["a", 7])), Err(at(Reject::Malformed, "tags[1]")));
    assert_eq!(tags(json!([])), Err(at(Reject::Count, "tags")));
    assert_eq!(tags(json!(["a", "b", "c", "d"])), Err(at(Reject::Count, "tags")));
    assert_eq!(tags(json!("a")), Err(at(Reject::Malformed, "tags")));
}

#[test]
fn markdown_that_must_hold_something_is_refused_when_it_holds_only_white_space() {
    let module = parse("journal", &JOURNAL.replace("max_bytes = 6144", "max_bytes = 6144, nonempty = true"), &[], None).unwrap();
    let schema = crate::tool::schema_in_module(&module.actions[0], &module, "en");
    assert_eq!(schema["properties"]["body"]["minLength"], 1);
    let registry = Registry { actions: module.actions };
    let now = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let body = |body: &str| registry.check_call("journal_write", &json!({"title": "x", "body": body}).to_string(), &["journal.write".to_string()], &now);
    for t in ["", " ", "\n\t \n", "\u{a0}"] {
        assert_eq!(body(t).unwrap_err(), at(Reject::Text, "body"), "{t:?}");
    }
    assert_eq!(body("\n a \n").unwrap().args["body"], "\n a \n", "what is there arrives unchanged");
    let refused = parse("journal", &JOURNAL.replace("max = 20 }", "max = 20, nonempty = true }"), &[], None).unwrap_err();
    assert!(refused.contains("argument title: only a markdown argument can be nonempty"), "{refused}");
}

#[test]
fn markdown_arrives_unchanged() {
    let note = "# Ausflug\n\n- [ ] **Karten** kaufen\n- [x] Zug: 8:15?\n\t- Gleis 3\n\n1. eins  \n2. zwei\n\n`a < b` | „Zitat“ 🎒\n";
    assert_eq!(body(note).unwrap(), note);
    // an empty body is content too: a note with a title only, a passage that is replaced by nothing
    assert_eq!(body("").unwrap(), "");
    assert_eq!(body("  \n").unwrap(), "  \n");
}

#[test]
fn windows_line_breaks_become_plain_ones() {
    assert_eq!(body("- [ ] eins\r\n- [ ] zwei\r\n\r\n").unwrap(), "- [ ] eins\n- [ ] zwei\n\n");
}

#[test]
fn markdown_refuses_other_control_characters() {
    for c in ['\0', '\u{7}', '\u{8}', '\u{b}', '\u{c}', '\r', '\u{1b}', '\u{7f}', '\u{85}'] {
        assert_eq!(body(&format!("eins{c}zwei")), Err(at(Reject::Text, "body")), "{c:?}");
    }
}

#[test]
fn max_bytes_counts_the_bytes_of_the_encoded_string() {
    // 6144 bytes less the two quotes
    let room = 6142;
    assert!(body(&"a".repeat(room)).is_ok());
    assert_eq!(body(&"a".repeat(room + 1)), Err(at(Reject::TooLarge, "body")));
    // a line break and a quote are escaped to two bytes, ü has two in UTF-8, € three
    for (c, bytes) in [("\n", 2), ("\"", 2), ("\\", 2), ("ü", 2), ("€", 3)] {
        assert!(body(&c.repeat(room / bytes)).is_ok(), "{c:?}");
        assert_eq!(body(&c.repeat(room / bytes + 1)), Err(at(Reject::TooLarge, "body")), "{c:?}");
    }
}

#[test]
fn the_schema_only_offers_what_the_check_takes() {
    let module = journal();
    let schema = crate::tool::schema_in_module(&module.actions[0], &module, "en");
    assert_eq!(schema["properties"]["title"], json!({"type": "string", "maxLength": 20, "description": "The title. One line, punctuation allowed."}));
    let chars = schema["properties"]["body"]["maxLength"].as_u64().unwrap() as usize;
    assert_eq!(chars, 3071);
    let widest = json!({"title": "\"".repeat(20), "body": "\r\n".repeat(chars / 2)});
    assert!(write(&widest).is_ok());
}

#[test]
fn the_loader_takes_markdown_that_leaves_room_for_the_rest() {
    let largest = crate::actions::largest_object(&journal().actions[0].args);
    assert!(largest > 6144 && largest <= MAX_ARGUMENTS_BYTES, "{largest}");
    let refused = |module: String, why: &str| {
        let e = parse("journal", &module, &[], None).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    refused(JOURNAL.replace("6144", "8192"), "a call within its limits can take");
    refused(JOURNAL.replace("max_bytes = 6144", "max = 6144"), "argument body: markdown is limited by max_bytes, not by max");
    refused(JOURNAL.replace("max_bytes = 6144", "max_bytes = 3"), "argument body: max_bytes must be at least 4");
    refused(JOURNAL.replace("max = 20", "max_bytes = 20"), "argument title: only a markdown argument has max_bytes");
    // without max_bytes the default holds
    let default = parse("journal", &JOURNAL.replace(", max_bytes = 6144", ""), &[], None).unwrap();
    assert_eq!(crate::actions::largest_object(&default.actions[0].args), largest);
}

#[test]
fn an_argument_that_another_one_stands_for_is_neither_needed_nor_looked_at() {
    let registry = Registry { actions: parse("journal", &JOURNAL.replace("max = 20 }", "max = 20, unless = \"id\" }"), &[], None).unwrap().actions };
    let now = "2026-11-18T14:00[Europe/Berlin]".parse().unwrap();
    let write = |arguments: Value| registry.check_call("journal_write", &arguments.to_string(), &["journal.write".to_string()], &now).map(|c| Value::Object(c.args));
    assert_eq!(write(json!({"id": "x7k2"})), Ok(json!({"id": "x7k2"})));
    assert_eq!(write(json!({"id": "x7k2", "title": "eins\nzwei"})), Ok(json!({"id": "x7k2"})));
    assert_eq!(write(json!({"title": "Garten"})), Ok(json!({"title": "Garten"})));
    // without either it is missing as ever, and an id that is none does not stand for anything
    for nothing in [json!({}), json!({"id": null}), json!({"title": null, "id": null})] {
        assert_eq!(write(nothing), Err(at(Reject::MissingField, "title")));
    }
    assert_eq!(write(json!({"title": "Garten", "id": ""})), Err(at(Reject::Text, "id")));
}

#[test]
fn an_argument_can_only_give_way_to_an_optional_one_beside_it() {
    for (other, problem) in [("nummer", "no other argument"), ("title", "no other argument"), ("body", "required itself")] {
        let journal = JOURNAL.replace("max = 20 }", &format!("max = 20, unless = \"{other}\" }}")).replace("max_bytes = 6144", "max_bytes = 6144, required = true");
        let refused = parse("journal", &journal, &[], None).err().unwrap();
        assert!(refused.contains("argument title: unless") && refused.contains(problem), "{other}: {refused}");
    }
}
