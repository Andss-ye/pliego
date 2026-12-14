use pliego_core::{Change, End, Shape, apply, parse, write};

const BOARD: &str = "pliego 1\nbox a 0 0 100 50\nbox b 300 0 100 50\narrow a1 a -> b\nink i 0,0 10,10\n";

fn doc() -> pliego_core::Doc {
    parse(BOARD).unwrap()
}

#[test]
fn put_replaces_by_id_and_appends_new_items_and_the_inverse_restores() {
    let mut d = doc();
    let mut moved = d.items[0].clone();
    moved.shape = Shape::Rect {
        kind: pliego_core::RectKind::Box,
        x: 10.0,
        y: 10.0,
        w: 100.0,
        h: 50.0,
    };
    let mut fresh = d.items[0].clone();
    fresh.id = "c".into();
    let inverse = apply(
        &mut d,
        &Change {
            put: vec![moved.clone(), fresh],
            ..Default::default()
        },
    );
    assert_eq!(d.items[0], moved);
    assert_eq!(d.items.last().unwrap().id, "c");
    apply(&mut d, &inverse);
    assert_eq!(write(&d).unwrap(), BOARD);
}

#[test]
fn removing_a_shape_frees_the_arrows_that_pointed_to_it() {
    let mut d = doc();
    let inverse = apply(
        &mut d,
        &Change {
            remove: vec!["b".into()],
            ..Default::default()
        },
    );
    let arrow = d.items.iter().find(|i| i.id == "a1").unwrap();
    assert_eq!(
        arrow.shape,
        Shape::Arrow {
            from: End::Item("a".into()),
            to: End::Point(350.0, 25.0)
        }
    );
    assert!(parse(&write(&d).unwrap()).is_ok());
    apply(&mut d, &inverse);
    assert_eq!(parse(&write(&d).unwrap()).unwrap().items.len(), 4);
    assert!(d.items.iter().any(|i| i.id == "b"));
    assert_eq!(
        d.items.iter().find(|i| i.id == "a1").unwrap().shape,
        doc().items[2].shape
    );
}

#[test]
fn removing_an_unknown_id_does_nothing() {
    let mut d = doc();
    let inverse = apply(
        &mut d,
        &Change {
            remove: vec!["nada".into()],
            ..Default::default()
        },
    );
    assert_eq!(d, doc());
    assert!(inverse.is_empty());
}

#[test]
fn a_change_applies_on_top_of_what_someone_else_added() {
    // El agente agregó «z» después de que el usuario empezó a mover «a».
    let mut theirs = parse(&format!("{BOARD}box z 0 200 10 10\n")).unwrap();
    let mut moved = doc().items[0].clone();
    moved.label = Some("API".into());
    apply(
        &mut theirs,
        &Change {
            put: vec![moved],
            ..Default::default()
        },
    );
    assert!(theirs.items.iter().any(|i| i.id == "z"));
    assert_eq!(theirs.items[0].label.as_deref(), Some("API"));
}

fn ids(d: &pliego_core::Doc) -> Vec<&str> {
    d.items.iter().map(|i| i.id.as_str()).collect()
}

fn remove(list: &[&str]) -> Change {
    Change {
        remove: list.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn undoing_a_delete_puts_items_back_where_they_were() {
    let mut d = parse("pliego 1\nbox a 0 0 1 1\nbox b 0 0 1 1\nbox c 0 0 1 1\n").unwrap();
    let undo = apply(&mut d, &remove(&["a"]));
    apply(&mut d, &undo);
    assert_eq!(ids(&d), ["a", "b", "c"]);
    let undo = apply(&mut d, &remove(&["b", "a"]));
    apply(&mut d, &undo);
    assert_eq!(ids(&d), ["a", "b", "c"]);
}

#[test]
fn redo_of_deleting_a_shape_and_its_arrow_leaves_no_loose_arrow() {
    let mut d = doc();
    let undo = apply(&mut d, &remove(&["a", "b", "a1", "i"]));
    assert!(d.items.is_empty());
    let redo = apply(&mut d, &undo);
    assert_eq!(write(&d).unwrap(), BOARD);
    apply(&mut d, &redo);
    assert!(d.items.is_empty(), "{:?}", ids(&d));
}

#[test]
fn a_new_item_never_replaces_one_with_the_same_id() {
    // El agente agregó su propia «a2» mientras el usuario dibujaba una flecha con ese id.
    let mut d = parse(&format!("{BOARD}arrow a2 b -> a\n")).unwrap();
    let mut mine = d.items[2].clone();
    mine.id = "a2".into();
    let undo = apply(
        &mut d,
        &Change {
            insert: vec![(usize::MAX, mine)],
            ..Default::default()
        },
    );
    assert_eq!(ids(&d), ["a", "b", "a1", "i", "a2", "a2-2"]);
    assert!(parse(&write(&d).unwrap()).is_ok());
    apply(&mut d, &undo);
    assert_eq!(ids(&d), ["a", "b", "a1", "i", "a2"]);
}
