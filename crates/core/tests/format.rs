use pliego_core::{Color, Doc, End, Item, Look, PathKind, RectKind, Shape, parse, write};

#[test]
fn empty_board_is_just_the_header() {
    let doc = parse("pliego 1\n").unwrap();
    assert_eq!(doc, Doc::default());
    assert_eq!(write(&doc).unwrap(), "pliego 1\n");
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
        ("pliego 1\narrow x a -> b\n", 2, "«a»"),
        ("pliego 1\ntext t 0 0\n", 2, "texto"),
        ("pliego 1\nbox a \"sin cerrar 0 0 10 10\n", 2, "comilla"),
        ("pliego 1\nbox a 0 0 -10 10\n", 2, "tamaño"),
        ("pliego 1\nink i 0,0\n", 2, "dos puntos"),
        ("pliego 1\nbox a,b 0 0 10 10\n", 2, "id"),
        ("pliego 1\nbox -> 0 0 10 10\n", 2, "id"),
        ("pliego 1\narrow a a -> 0,0\n", 2, "flecha"),
        (
            "pliego 1\nbox b 0 0 1 1\narrow a b -> c\narrow c 0,0 -> b\n",
            3,
            "flecha",
        ),
    ];
    for (text, line, word) in cases {
        let err = parse(text).expect_err(text);
        assert_eq!(err.line, line, "{text:?} → {err}");
        assert!(err.message.contains(word), "{text:?} → {err}");
    }
}

#[test]
fn arrow_can_point_to_an_item_defined_later() {
    let doc = parse("pliego 1\narrow a x -> y\nbox x 0 0 10 10\nbox y 50 0 10 10\n").unwrap();
    assert_eq!(doc.items.len(), 3);
}

#[test]
fn write_refuses_what_parse_would_refuse() {
    let rect = Shape::Rect {
        kind: RectKind::Box,
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 10.0,
    };
    let item = |id: &str, shape: Shape, label: Option<&str>, look: Look| Item {
        id: id.into(),
        shape,
        label: label.map(Into::into),
        look,
    };
    let bad = [
        item("my box", rect.clone(), None, Look::default()),
        item("a,b", rect.clone(), None, Look::default()),
        item("", rect.clone(), None, Look::default()),
        item("t", Shape::Text { x: 0.0, y: 0.0 }, None, Look::default()),
        item(
            "i",
            Shape::Path {
                kind: PathKind::Ink,
                points: vec![(f32::NAN, 0.0), (1.0, 1.0)],
            },
            None,
            Look::default(),
        ),
        item(
            "i",
            Shape::Path {
                kind: PathKind::Line,
                points: vec![(0.0, 0.0)],
            },
            None,
            Look::default(),
        ),
        item(
            "b",
            Shape::Rect {
                kind: RectKind::Box,
                x: 0.0,
                y: 0.0,
                w: -1.0,
                h: 10.0,
            },
            None,
            Look::default(),
        ),
        item(
            "b",
            rect.clone(),
            None,
            Look {
                color: Color::Rgb(0x1000000),
                ..Look::default()
            },
        ),
        item(
            "a",
            Shape::Arrow {
                from: End::Item("1,2".into()),
                to: End::Point(0.0, 0.0),
            },
            None,
            Look::default(),
        ),
    ];
    for bad in bad {
        let doc = Doc {
            items: vec![bad.clone()],
            ..Doc::default()
        };
        assert!(write(&doc).is_err(), "{bad:?}");
    }
}
