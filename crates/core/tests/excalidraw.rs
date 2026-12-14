use pliego_core::excalidraw::to_excalidraw;
use pliego_core::parse;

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
fn solid_without_bg_exports_the_light_tone() {
    let doc = parse("pliego 1\nbox api \"API\" 0 0 160 80 color=blue fill=solid\n").unwrap();
    let file: serde_json::Value = serde_json::from_str(&to_excalidraw(&doc)).unwrap();
    let bg = file["elements"][0]["backgroundColor"].as_str().unwrap();
    assert_ne!(bg, "#1971c2");
    assert_eq!(bg, "#98bfe4");
}
