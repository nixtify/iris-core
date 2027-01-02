//! Which modules a build has: those of the platforms it was made for (the features `mobile`, `desktop`, `server`),
//! and every module when it was made for none. Run once per platform in CI, it fails when a module of another
//! platform is compiled in.

use iris_core::actions::registry;
use iris_core::modules::{self, Profile};
use std::path::Path;

#[test]
fn a_build_has_the_modules_of_its_platforms_and_no_others() {
    let built = modules::built_for();
    let source = modules::load_dir(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../modules"))).unwrap();
    let expected: Vec<&str> = source.iter().filter(|m| built.is_empty() || m.profiles.iter().any(|p| built.contains(p))).map(|m| m.id.as_str()).collect();
    let compiled: Vec<&str> = modules::all().iter().map(|m| m.id.as_str()).collect();
    assert_eq!(compiled, expected, "built for {built:?}");
    assert!(registry().all().iter().all(|a| compiled.contains(&a.family())), "an action without its module");
}

#[test]
fn what_only_a_phone_has_is_in_no_other_build() {
    let built = modules::built_for();
    let phone = built.is_empty() || built.contains(&Profile::Mobile);
    for id in ["alarm", "call", "flashlight", "notification"] {
        assert_eq!(modules::get(id).is_some(), phone, "{id}, built for {built:?}");
    }
    for id in ["alarm.set", "call.start", "notification.reply"] {
        assert_eq!(registry().get(id).is_some(), phone, "{id}, built for {built:?}");
    }
    // what every platform has
    assert!(modules::get("timer").is_some() && registry().get("note.create").is_some());
    assert_eq!(modules::built_only_for(Profile::Desktop), built == [Profile::Desktop]);
}
