//! The skills of a build go with its modules: every action that a skill carries out has that skill, and a skill of
//! another platform is not compiled in.

use iris_core::actions::registry;
use iris_core::modules::{self, Profile};

fn skill_ids() -> Vec<String> {
    iris_skills::all().iter().map(|s| s.manifest().parse::<toml::Table>().unwrap()["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn every_action_of_a_skill_has_its_skill() {
    let skills = skill_ids();
    for action in registry().all() {
        if let Some(skill) = action.skill() {
            assert!(skills.iter().any(|s| s == skill), "{} is carried out by the skill {skill}, which this build does not have", action.id);
        }
    }
}

#[test]
fn the_alarm_skill_is_the_phones() {
    let built = modules::built_for();
    let phone = built.is_empty() || built.contains(&Profile::Mobile);
    assert_eq!(skill_ids().iter().any(|s| s == "alarm"), phone, "built for {built:?}");
    assert_eq!(modules::get("alarm").is_some(), phone);
}
