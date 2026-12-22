use super::super::markdown::{escape, quote};

#[test]
fn plain_text_stays_readable() {
    for text in [
        "2 * 3", "snake_case", "Rock & Pop", "AT&T", "a < b", "<3", "5 ~ 6 €", "C#", "1. Mai", "- Strich", "+49 30",
        "a]b", "Äpfel!", "x | y", "https://example.org/Brot_(Rezept)~1?a=_b&copy;", "(siehe www.example.org/~a/_b)",
    ] {
        assert_eq!(escape(text), text);
    }
}

#[test]
fn what_markdown_would_read_gets_a_backslash() {
    for (text, escaped) in [
        ("*wichtig*", r"\*wichtig\*"),
        ("_kursiv_", r"\_kursiv\_"),
        ("__init__", r"\_\_init\_\_"),
        ("~~weg~~", r"\~\~weg\~\~"),
        ("`rm`", r"\`rm\`"),
        ("[x] fertig", r"\[x] fertig"),
        ("![Bild](a.png)", r"!\[Bild](a.png)"),
        ("<b>fett</b>", r"\<b>fett\</b>"),
        ("<!-- a", r"\<!-- a"),
        ("&amp; &#38;", r"\&amp; \&#38;"),
        ("# Titel #", r"\# Titel \#"),
        (r"C:\neu", r"C:\\neu"),
        ("https://example.org/*a* _b_", r"https://example.org/\*a\* \_b\_"),
        ("a\nb", "a b"),
    ] {
        assert_eq!(escape(text), escaped);
    }
}

#[test]
fn a_quote_has_every_line() {
    assert_eq!(quote("", "  "), "");
    assert_eq!(quote(" \n", "  "), "");
    assert_eq!(quote("a\r\nb\rc\n\n  d\n\n", "  "), "  > a\n  > b\n  > c\n  >\n  >   d\n");
}
