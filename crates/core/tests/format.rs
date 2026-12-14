use pliego_core::{
    Color, Dash, Doc, End, Fill, Head, Item, Look, Palette, PathKind, RectKind, Shape, Size, Style, parse, write,
};

const SAMPLE: &str = "pliego 1 style=draw
# arquitectura mínima
box api \"API Gateway\" 0 0 160 80 color=blue fill=semi
ellipse db \"Postgres\" 300 0 140 80
diamond q 120 200 80 80
arrow a1 api -> db \"SQL\" dash=dashed
arrow a2 0,300 -> q head=both
text t1 \"Notas \\\"rápidas\\\"\" 0 140 size=s font=mono
ink i1 0,200 10,205 20.5,203
note n1 \"recordar\" 400 200 120 80 bg=#ffe8a3 fill=solid
";

#[test]
fn reads_every_kind() {
    let doc = parse(SAMPLE).unwrap();
    assert_eq!(doc.style, Style::Draw);
    let ids: Vec<&str> = doc.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["api", "db", "q", "a1", "a2", "t1", "i1", "n1"]);

    let api = &doc.items[0];
    assert_eq!(
        api.shape,
        Shape::Rect {
            kind: RectKind::Box,
            x: 0.0,
            y: 0.0,
            w: 160.0,
            h: 80.0
        }
    );
    assert_eq!(api.label.as_deref(), Some("API Gateway"));
    assert_eq!(api.look.color, Color::Named(Palette::Blue));
    assert_eq!(api.look.fill, Fill::Semi);

    assert_eq!(doc.items[2].label, None);
    assert_eq!(
        doc.items[3].shape,
        Shape::Arrow {
            from: End::Item("api".into()),
            to: End::Item("db".into())
        }
    );
    assert_eq!(doc.items[3].look.dash, Dash::Dashed);
    assert_eq!(
        doc.items[4].shape,
        Shape::Arrow {
            from: End::Point(0.0, 300.0),
            to: End::Item("q".into())
        }
    );
    assert_eq!(doc.items[4].look.head, Head::Both);
    assert_eq!(doc.items[5].label.as_deref(), Some("Notas \"rápidas\""));
    assert_eq!(doc.items[5].look.size, Size::S);
    assert_eq!(doc.items[7].look.bg, Some(Color::Rgb(0xffe8a3)));
}

#[test]
fn writes_back_what_it_reads() {
    let doc = parse(SAMPLE).unwrap();
    let text = write(&doc).unwrap();
    assert_eq!(parse(&text).unwrap(), doc);
    // Los valores por defecto no se escriben: el archivo queda corto.
    assert!(text.contains("ellipse db \"Postgres\" 300 0 140 80\n"));
    assert!(!text.contains("dash=solid"));
}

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
                rough: 3,
                ..Look::default()
            },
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
            "b",
            rect.clone(),
            None,
            Look {
                angle: f32::INFINITY,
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

#[test]
fn label_color_and_position_round_trip() {
    let text = "pliego 1\nbox a \"API\" 0 0 100 50 text=red align=top-left\nbox b 0 100 100 50\n";
    let doc = parse(text).unwrap();
    assert_eq!(
        doc.items[0].look.text,
        Some(pliego_core::Color::Named(pliego_core::Palette::Red))
    );
    assert_eq!(doc.items[0].look.align, pliego_core::Align::TOP_LEFT);
    assert_eq!(doc.items[1].look.align, pliego_core::Align::CENTER);
    assert_eq!(write(&doc).unwrap(), text);
    assert!(parse("pliego 1\nbox a 0 0 1 1 align=middle\n").is_err());
}

#[test]
fn a_free_label_position_round_trips() {
    let text = "pliego 1\nbox a \"API\" 0 0 100 50 align=0.3,0.75\n";
    let doc = parse(text).unwrap();
    assert_eq!(doc.items[0].look.align, pliego_core::Align { x: 0.3, y: 0.75 });
    assert_eq!(write(&doc).unwrap(), text);
}

#[test]
fn a_label_position_on_a_preset_is_written_by_name_and_center_is_not_written() {
    let doc = parse("pliego 1\nbox a \"A\" 0 0 1 1 align=0,1\nbox b \"B\" 0 0 1 1 align=0.5,0.5\n").unwrap();
    let text = write(&doc).unwrap();
    assert!(text.contains("box a \"A\" 0 0 1 1 align=bottom-left\n"));
    assert!(text.contains("box b \"B\" 0 0 1 1\n"));
}

#[test]
fn a_free_label_position_is_clamped_and_garbage_is_an_error() {
    let doc = parse("pliego 1\nbox a 0 0 1 1 align=-2,1.5\n").unwrap();
    assert_eq!(doc.items[0].look.align, pliego_core::Align::BOTTOM_LEFT);
    for bad in [
        "align=0.3",
        "align=a,b",
        "align=0.1,0.2,0.3",
        "align=0.3,",
        "align=nan,0",
    ] {
        assert!(parse(&format!("pliego 1\nbox a 0 0 1 1 {bad}\n")).is_err(), "{bad}");
    }
}
