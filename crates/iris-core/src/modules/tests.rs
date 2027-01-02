use super::*;
use std::path::PathBuf;

fn repo_modules() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../modules"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("iris-modules-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const KETTLE: &str = r#"[module]
id = "kettle"
profiles = ["mobile"]

[[action]]
id = "kettle.boil"
risk = "act"
exec = "host"
args = [{ name = "litres", kind = "number", min = 0, max = 2 }]
"#;

#[test]
fn the_engine_has_exactly_the_modules_on_disk() {
    // build.rs compiles in every directory that is for the platforms of this build: nothing is listed by hand
    let mut disk = load_dir(&repo_modules()).unwrap();
    assert!(disk.len() >= 30, "{} modules", disk.len());
    disk.retain(|m| built_for().is_empty() || m.profiles.iter().any(|p| built_for().contains(p)));
    let ids = |m: &[Module]| m.iter().map(|m| (m.id.clone(), m.actions.iter().map(|a| a.id.clone()).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(ids(all()), ids(&disk));
}

#[test]
fn a_new_module_directory_is_found_without_touching_another_file() {
    // the modules of the repository plus one more directory: the same loader as the build finds it, with its tool,
    // its words and its guidance; no list, registry or other file names it
    let root = scratch("new");
    for m in std::fs::read_dir(repo_modules()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        for f in ["module.toml", "lang/de.toml", "lang/en.toml"] {
            if let Ok(t) = std::fs::read_to_string(m.join(f)) {
                write(&root.join(m.file_name().unwrap()).join(f), &t);
            }
        }
    }
    write(&root.join("kettle/module.toml"), KETTLE);
    write(&root.join("kettle/lang/de.toml"), "[tools]\n\"kettle.boil\" = \"Den Wasserkocher einschalten.\"\n");
    write(&root.join("kettle/SKILL.md"), "---\nname: kettle\ndescription: Tea and coffee.\n---\nBoil before brewing.\n");
    let found = load_dir(&root).unwrap();
    assert_eq!(found.len(), load_dir(&repo_modules()).unwrap().len() + 1);
    let kettle = found.iter().find(|m| m.id == "kettle").unwrap();
    assert_eq!(kettle.actions[0].id, "kettle.boil");
    assert_eq!(kettle.actions[0].profiles, vec![Profile::Mobile]);
    assert_eq!(kettle.words["de"].tools["kettle.boil"], "Den Wasserkocher einschalten.");
    let skill = kettle.skill.as_ref().unwrap();
    assert_eq!((skill.description.as_str(), skill.body.as_str()), ("Tea and coffee.", "Boil before brewing."));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_module_that_does_not_fit_its_directory_is_refused() {
    let wrong_dir = parse("teapot", KETTLE, &[], None).unwrap_err();
    assert!(wrong_dir.contains("not the directory name"), "{wrong_dir}");
    let foreign = KETTLE.replace("id = \"kettle.boil\"", "id = \"timer.boil\"");
    assert!(parse("kettle", &foreign, &[], None).unwrap_err().contains("is not kettle.<verb>"));
    let typo = parse("kettle", KETTLE, &[("en", "[tools]\n\"kettle.bol\" = \"x\"\n")], None).unwrap_err();
    assert!(typo.contains("kettle.bol is described but no action"), "{typo}");
    let arg = parse("kettle", KETTLE, &[("en", "[args]\n\"kettle.boil.litre\" = \"x\"\n")], None).unwrap_err();
    assert!(arg.contains("no argument"), "{arg}");
    assert!(parse("kettle", KETTLE, &[], Some("Boil.")).unwrap_err().contains("front matter"));
    for empty in ["---\nname: kettle\ndescription: Tea.\n---", "---\nname: kettle\ndescription: Tea.\n---\n \n"] {
        assert!(parse("kettle", KETTLE, &[], Some(empty)).unwrap_err().contains("a text after it"));
    }
    assert!(parse("kettle", &KETTLE.replace("[\"mobile\"]", "[]"), &[], None).unwrap_err().contains("no profile"));
    assert!(parse("kettle", &KETTLE.replace("profiles", "profile"), &[], None).is_err());
}

#[test]
fn an_action_can_ask_after_results_and_a_misspelt_field_is_refused() {
    let with = |line: &str| parse("kettle", &KETTLE.replace("risk = \"act\"", &format!("risk = \"act\"\n{line}")), &[], None);
    assert!(!with("").unwrap().actions[0].confirm_after_results);
    assert!(with("confirm_after_results = true").unwrap().actions[0].confirm_after_results);
    // ignored, it would leave the action without its question and nobody would notice
    let typo = with("confirm_after_result = true").unwrap_err();
    assert!(typo.contains("confirm_after_result"), "{typo}");
    // the same inside an argument, where the action's field has no effect either
    for wrong in ["requird = true", "confirm_after_results = true"] {
        let refused = parse("kettle", &KETTLE.replace("min = 0", &format!("min = 0, {wrong}")), &[], None).unwrap_err();
        assert!(refused.contains(wrong.split(' ').next().unwrap()), "{refused}");
    }
}

#[test]
fn guidance_that_begins_with_a_list_keeps_its_first_dash() {
    for newline in ["\n", "\r\n"] {
        let text = ["---", "name: kettle", "description: Tea.", "---", "", "- Boil first.", "- Then brew.", ""].join(newline);
        let module = parse("kettle", KETTLE, &[], Some(&text)).unwrap();
        assert_eq!(module.skill.unwrap().body, ["- Boil first.", "- Then brew."].join(newline));
    }
}

#[test]
fn every_module_runs_somewhere_and_phone_hardware_only_on_the_phone() {
    let disk = load_dir(&repo_modules()).unwrap();
    let profiles = |id: &str| &disk.iter().find(|m| m.id == id).unwrap().profiles;
    for m in &disk {
        assert!(!m.profiles.is_empty(), "{}", m.id);
    }
    assert_eq!(*profiles("flashlight"), [Profile::Mobile]);
    assert!(profiles("timer").contains(&Profile::Server));
}

#[test]
fn a_yes_names_only_what_the_action_has() {
    let with = |confirm: &str| {
        let words = format!("[tools]\n\"kettle.boil\" = \"Boil water.\"\n[confirm]\n{confirm}\n");
        parse("kettle", KETTLE, &[("en", &words)], None)
    };
    let kettle = with(r#""kettle.boil" = { words = ["boil"], yes = "Yes, boil {litres} litres" }"#).unwrap();
    assert_eq!(kettle.words["en"].confirm["kettle.boil"].slots(), ["litres"]);
    for (wrong, why) in [
        (r#""kettle.boil" = { words = ["boil"], yes = "Yes, boil {water}" }"#, "{water} is no argument"),
        (r#""kettle.boil" = { words = [] }"#, "words needs"),
        (r#""kettle.boil" = { words = ["boil water"] }"#, "words needs"),
        (r#""kettle.brew" = { words = ["brew"] }"#, "no action"),
    ] {
        let error = with(wrong).unwrap_err();
        assert!(error.contains(why) && error.contains("lang/en.toml"), "{error}");
    }
    assert_eq!(confirm_words("reminder.delete", "xx").map(|c| &c.words), confirm_words("reminder.delete", "en").map(|c| &c.words));
}

#[test]
fn a_preview_is_for_changes_of_the_workspace_only() {
    let flagged = |action: &str| {
        let module = format!("[module]\nid = \"box\"\nprofiles = [\"mobile\"]\n[[action]]\nid = \"box.empty\"\npreview = true\n{action}\n");
        parse("box", &module, &[], None).map(|m| m.actions[0].preview)
    };
    assert_eq!(flagged("risk = \"delete\"\nexec = \"skill:notes\"\nneed = [\"workspace\"]"), Ok(true));
    for wrong in ["risk = \"delete\"\nexec = \"host\"\nneed = [\"workspace\"]", "risk = \"delete\"\nexec = \"skill:lists\"", "risk = \"read\"\nexec = \"skill:notes\"\nneed = [\"workspace\"]"] {
        let error = flagged(wrong).unwrap_err();
        assert!(error.contains("box.empty") && error.contains("preview"), "{error}");
    }
}
