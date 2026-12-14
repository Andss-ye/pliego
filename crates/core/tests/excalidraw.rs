use pliego_core::excalidraw::{from_excalidraw, to_excalidraw};
use pliego_core::{Align, Color, End, Fill, Palette, RectKind, Shape, parse, write};

const BOARD: &str = "pliego 1
box api \"API\" 0 0 160 80 color=blue fill=hachure size=l align=top-left text=red
ellipse db \"Postgres\" 300 0 140 80 color=#336699 fill=solid bg=#ffe8a3 dash=dashed rough=2
diamond q \"¿ok?\" 120 200 80 80 fill=cross color=green rough=0 angle=30 font=mono align=bottom-right
frame f \"Grupo\" -20 -40 500 340 dash=dotted
arrow a1 api -> db \"SQL\" head=both dash=dashed align=bottom text=violet size=s
arrow a2 0,300 -> q head=start color=orange
arrow a3 q -> 90.5,400.25 head=none
line l1 0,300 50,320 100,310 color=#112233 size=xl
ink i1 10,10 12,14 20,18 color=grey
text t1 \"Notas\\nrápidas\" 0 140 size=xl font=sans color=red
box vacia 500 0 40 40
";

#[test]
fn round_trip_keeps_the_board() {
    let doc = parse(BOARD).unwrap();
    let (back, skipped) = from_excalidraw(&to_excalidraw(&doc)).unwrap();
    assert_eq!(skipped, 0);
    assert_eq!(write(&back).unwrap(), write(&doc).unwrap());
}

#[test]
fn export_has_the_fields_excalidraw_requires() {
    let doc = parse(BOARD).unwrap();
    let file: serde_json::Value = serde_json::from_str(&to_excalidraw(&doc)).unwrap();
    assert_eq!(file["type"], "excalidraw");
    assert_eq!(file["version"], 2);
    assert_eq!(file["source"], "pliego");
    assert_eq!(file["appState"]["viewBackgroundColor"], "#fbfaf7");
    let elements = file["elements"].as_array().unwrap();
    for el in elements {
        for key in [
            "id",
            "type",
            "x",
            "y",
            "width",
            "height",
            "angle",
            "strokeColor",
            "backgroundColor",
            "fillStyle",
            "strokeWidth",
            "strokeStyle",
            "roughness",
            "opacity",
            "seed",
            "version",
            "versionNonce",
            "isDeleted",
            "groupIds",
            "frameId",
            "boundElements",
            "updated",
            "link",
            "locked",
            "roundness",
        ] {
            assert!(el.get(key).is_some(), "{} sin «{key}»", el["id"]);
        }
        assert_eq!(el["opacity"], 100);
    }
    let by = |id: &str| elements.iter().find(|e| e["id"] == id).unwrap();
    // La etiqueta es un texto aparte que apunta a su contenedor y el contenedor la lista.
    let label = elements.iter().find(|e| e["containerId"] == "a1").unwrap();
    assert!(
        by("a1")["boundElements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["id"] == label["id"])
    );
    // La flecha unida declara sus uniones y la figura la lista.
    assert_eq!(by("a1")["startBinding"]["elementId"], "api");
    assert_eq!(by("a1")["endBinding"]["elementId"], "db");
    assert!(
        by("api")["boundElements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["id"] == "a1")
    );
    assert!(by("a2")["startBinding"].is_null());
    assert_eq!(by("f")["name"], "Grupo");
}

#[test]
fn imports_a_hand_written_excalidraw_file() {
    let (doc, skipped) = from_excalidraw(include_str!("../../../examples/login.excalidraw")).unwrap();
    assert_eq!(skipped, 2);
    assert_eq!(doc.items.len(), 3);

    let form = &doc.items[0];
    assert_eq!(form.id, "Xk3pZq9aBw1");
    assert_eq!(form.label.as_deref(), Some("Formulario\nde login"));
    assert_eq!(form.look.color, Color::Named(Palette::Blue));
    assert_eq!(form.look.fill, Fill::Solid);
    assert_eq!(form.look.align, Align::CENTER);
    assert!(matches!(form.shape, Shape::Rect { kind: RectKind::Box, w, h, .. } if w == 180.0 && h == 80.0));

    assert!(matches!(
        doc.items[1].shape,
        Shape::Rect {
            kind: RectKind::Ellipse,
            ..
        }
    ));
    match &doc.items[2].shape {
        Shape::Arrow { from, to } => {
            assert_eq!(*from, End::Item("Xk3pZq9aBw1".into()));
            assert_eq!(*to, End::Item("Hq7rVnE2cP4".into()));
        }
        other => panic!("se esperaba una flecha y llegó {other:?}"),
    }
}

#[test]
fn invalid_ids_are_cleaned_without_collisions() {
    let json = r##"{"type":"excalidraw","elements":[
        {"id":"a b","type":"rectangle","x":0,"y":0,"width":10,"height":10},
        {"id":"a_b","type":"rectangle","x":0,"y":0,"width":10,"height":10},
        {"id":"a/b","type":"rectangle","x":0,"y":0,"width":10,"height":10},
        {"id":"ar","type":"arrow","x":0,"y":0,"width":5,"height":0,"points":[[0,0],[5,0]],
         "startBinding":{"elementId":"a b"},"endArrowhead":"arrow"}
    ]}"##;
    let (doc, skipped) = from_excalidraw(json).unwrap();
    assert_eq!(skipped, 0);
    let ids: Vec<&str> = doc.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["a_b_", "a_b", "a_b__", "ar"]);
    assert!(matches!(&doc.items[3].shape, Shape::Arrow { from: End::Item(id), .. } if id == "a_b_"));
    assert!(parse(&write(&doc).unwrap()).is_ok());
}

#[test]
fn invalid_json_is_an_error_in_spanish() {
    for bad in [
        "no es json",
        "[]",
        r#"{"type":"excalidraw"}"#,
        r#"{"type":"otro","elements":[]}"#,
    ] {
        let err = from_excalidraw(bad).unwrap_err();
        assert!(
            err.contains("JSON") || err.contains("Excalidraw") || err.contains("elements"),
            "{err}"
        );
    }
    assert!(from_excalidraw("{").unwrap_err().starts_with("JSON inválido"));
}

#[test]
fn round_trip_keeps_what_excalidraw_cannot_represent() {
    let text = include_str!("../../../examples/arquitectura.pliego");
    let extra = "pliego 1 style=clean\nnote n \"x\" 0 0 40 40 fill=solid\nnote m 0 0 40 40 bg=#fff3bf fill=hachure\nbox s \"y\" 0 0 40 40 fill=semi bg=#abcdef\n";
    for text in [text, extra] {
        let doc = parse(text).unwrap();
        let (back, skipped) = from_excalidraw(&to_excalidraw(&doc)).unwrap();
        assert_eq!(skipped, 0);
        assert_eq!(write(&back).unwrap(), write(&doc).unwrap());
    }
}

#[test]
fn solid_without_bg_exports_the_light_tone() {
    let doc = parse("pliego 1\nbox api \"API\" 0 0 160 80 color=blue fill=solid\n").unwrap();
    let file: serde_json::Value = serde_json::from_str(&to_excalidraw(&doc)).unwrap();
    let bg = file["elements"][0]["backgroundColor"].as_str().unwrap();
    assert_ne!(bg, "#1971c2");
    assert_eq!(bg, "#98bfe4");
    let (back, _) = from_excalidraw(&to_excalidraw(&doc)).unwrap();
    assert_eq!(write(&back).unwrap(), write(&doc).unwrap());
}

#[test]
fn text_inside_a_line_or_frame_stays_loose() {
    let json = r##"{"type":"excalidraw","elements":[
        {"id":"L1","type":"line","x":0,"y":0,"width":10,"height":0,"points":[[0,0],[10,0]]},
        {"id":"F1","type":"frame","x":0,"y":50,"width":50,"height":50,"name":"Marco"},
        {"id":"T1","type":"text","x":3,"y":4,"text":"hola","containerId":"L1"},
        {"id":"T2","type":"text","x":5,"y":60,"text":"adios","containerId":"F1"}
    ]}"##;
    let (doc, skipped) = from_excalidraw(json).unwrap();
    assert_eq!(skipped, 0);
    assert_eq!(doc.items.len(), 4);
    assert_eq!(doc.items[0].label, None);
    assert_eq!(doc.items[1].label.as_deref(), Some("Marco"));
    assert!(matches!(doc.items[2].shape, Shape::Text { x, y } if x == 3.0 && y == 4.0));
    assert_eq!(doc.items[2].label.as_deref(), Some("hola"));
    assert!(write(&doc).is_ok());
}

#[test]
fn a_free_label_position_survives_excalidraw() {
    let src = "pliego 1\nbox a \"API\" 0 0 160 80 align=0.3,0.75\nbox b \"B\" 0 100 160 80 align=top-left\n";
    let doc = parse(src).unwrap();
    let json = to_excalidraw(&doc);
    let (back, _) = from_excalidraw(&json).unwrap();
    assert_eq!(back.items[0].look.align, Align { x: 0.3, y: 0.75 });
    assert_eq!(back.items[1].look.align, Align::TOP_LEFT);
    assert!(json.contains("\"align\""), "el punto libre va en customData");
    assert_eq!(json.matches("\"align\"").count(), 1, "el preset no usa customData");
}

#[test]
fn an_alignment_changed_in_excalidraw_wins_over_the_saved_free_point() {
    let doc = parse("pliego 1\nbox a \"API\" 0 0 200 100 align=0.3,0.7\n").unwrap();
    let json = to_excalidraw(&doc);
    // 0,3 y 0,7 caen en la casilla del centro: Excalidraw la ve centrada.
    assert!(json.contains("\"verticalAlign\":\"middle\""), "{json}");
    assert!(json.contains("\"align\":[0.3,0.7]"), "sin decimales de más: {json}");
    let edited = json.replace("\"verticalAlign\":\"middle\"", "\"verticalAlign\":\"top\"");
    let (back, _) = from_excalidraw(&edited).unwrap();
    assert_eq!(back.items[0].look.align.cell().1, 0, "arriba, como en Excalidraw");
    let (same, _) = from_excalidraw(&json).unwrap();
    assert_eq!(same.items[0].look.align, Align { x: 0.3, y: 0.7 });
}
