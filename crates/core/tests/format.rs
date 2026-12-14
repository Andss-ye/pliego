use pliego_core::{Doc, parse};

#[test]
fn empty_board_is_just_the_header() {
    let doc = parse("pliego 1\n").unwrap();
    assert_eq!(doc, Doc::default());
}

#[test]
fn errors_name_the_line() {
    let cases = [
        ("", 1, "pliego 1"),
        ("pliego 2\n", 1, "versión"),
        ("pliego 1\nbox a 0 0 10\n", 2, "box"),
        ("pliego 1\nstar a 0 0\n", 2, "star"),
        ("pliego 1\nbox a 0 0 10 10 color=pink\n", 2, "pink"),
        ("pliego 1\nbox a 0 0 10 10 glow=1\n", 2, "glow"),
        ("pliego 1\nbox a 0 0 10 10\nbox a 5 5 10 10\n", 3, "repetido"),
        ("pliego 1\ntext t 0 0\n", 2, "texto"),
        ("pliego 1\nbox a \"sin cerrar 0 0 10 10\n", 2, "comilla"),
        ("pliego 1\nbox a 0 0 -10 10\n", 2, "tamaño"),
        ("pliego 1\nbox a,b 0 0 10 10\n", 2, "id"),
        ("pliego 1\nbox -> 0 0 10 10\n", 2, "id"),
    ];
    for (text, line, word) in cases {
        let err = parse(text).expect_err(text);
        assert_eq!(err.line, line, "{text:?} → {err}");
        assert!(err.message.contains(word), "{text:?} → {err}");
    }
}
