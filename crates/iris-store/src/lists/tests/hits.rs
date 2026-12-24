use super::*;
use crate::excerpt::Piece;
use crate::tags::{self, Owner};

fn line(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| if piece.hit { format!("[{}]", piece.text) } else { piece.text.clone() }).collect()
}

/// List, title and excerpt of each hit.
fn shown(f: &Fixture, query: &str) -> Vec<[String; 3]> {
    f.look(|r| hits(r, query)).first.iter().map(|hit| [hit.path.join("/"), line(&hit.title), line(&hit.found)]).collect()
}

#[test]
fn a_hit_shows_its_list_and_where_the_words_are() {
    let f = fixture();
    let (shopping, school) = (f.list("Einkauf"), f.list("Schule"));
    let add = |list: &str, title: &str, description: &str, remark: &str| {
        let content = Content { description: description.into(), remark: remark.into(), ..Content::titled(title) };
        f.change(|e| item::create(e, Target::List(list), &content))
    };
    add(&shopping, "Hafermilch", "", "im Angebot");
    add(&school, "Referat", "Thema:\n**Milch** und Käse", "Milch");
    assert_eq!(shown(&f, "milch"), [["Einkauf", "Hafer[milch]", ""], ["Schule", "Referat", "Thema: **[Milch]** und Käse"]]);
    // in the remark
    assert_eq!(shown(&f, "ANGEBOT"), [["Einkauf", "Hafermilch", "im [Angebot]"]]);
    assert_eq!(shown(&f, "referat kase"), [["Schule", "[Referat]", "Thema: **Milch** und [Käse]"]]);
    assert_eq!(f.look(|r| hits(r, "milch")).total, 2);
}

#[test]
fn a_tag_narrows_a_search_down() {
    let f = fixture();
    let (shopping, school) = (f.list("Einkauf"), f.list("Schule"));
    let [milk, poster] = [(&shopping, "Hafermilch"), (&school, "Plakat über Milch")].map(|(list, title)| f.item(Target::List(list), title));
    f.item(Target::List(&shopping), "Milchreis");
    f.change(|e| tags::add(e, Owner::Task, &milk, "Eilig"));
    f.change(|e| tags::add(e, Owner::Task, &poster, "Eilig"));
    let milk_hits = f.look(|r| hits_tagged(r, "hafer", " EILIG "));
    assert_eq!((milk_hits.total, line(&milk_hits.first[0].title)), (1, "[Hafer]milch".into()));
    assert_eq!(f.look(|r| hits_tagged(r, "reis", "Eilig")).total, 0);
    // the one changed last first, from every list
    assert_eq!(titles(&f.look(|r| tagged(r, "eilig"))), ["Plakat über Milch", "Hafermilch"]);
    f.change(|e| item::update(e, &milk, |content| content.remark = "im Angebot".into()));
    assert_eq!(titles(&f.look(|r| tagged(r, "eilig"))), ["Hafermilch", "Plakat über Milch"]);
    assert_eq!(f.refused(|e| tagged(e, "Eilg")), Refusal::not_found("tag", "Eilg"));
}
