//! Every function the network can name belongs to a module, so its words and context phrase live in data.

#[test]
fn every_label_of_the_network_belongs_to_a_module() {
    let meta = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/brain/meta.txt")).unwrap();
    let meta = iris_brain::Meta::parse(&meta);
    let (_, acts) = meta.labels.iter().find(|(head, _)| head == "act").expect("act head");
    let homeless: Vec<&String> = acts.iter().filter(|a| *a != "none" && iris_core::labels::module(a).is_none()).collect();
    assert!(homeless.is_empty(), "labels without a module ([labels] in modules/<id>/module.toml): {homeless:?}");
}
