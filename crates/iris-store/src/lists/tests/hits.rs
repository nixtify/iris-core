use super::*;
use crate::excerpt::Piece;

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
