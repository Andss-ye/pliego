use pliego_core::parse;
use pliego_render::{extent, hit};

const BOARD: &str = "pliego 1
frame f \"Grupo\" -50 -50 600 300
box a 0 0 100 50
box b 300 0 100 50
arrow a1 a -> b
ink i 0,200 50,200 100,200
text t \"Hola\" 0 120
box top 20 10 20 20
";

fn id(x: f32, y: f32) -> Option<String> {
    let doc = parse(BOARD).unwrap();
    hit(&doc, x, y, 6.0).map(|i| doc.items[i].id.clone())
}

#[test]
fn a_point_inside_a_shape_hits_it() {
    assert_eq!(id(50.0, 25.0).as_deref(), Some("a"));
}

#[test]
fn the_shape_on_top_wins() {
    assert_eq!(id(30.0, 20.0).as_deref(), Some("top"));
}

#[test]
fn near_an_arrow_or_a_stroke_hits_it() {
    assert_eq!(id(200.0, 27.0).as_deref(), Some("a1"));
    assert_eq!(id(60.0, 204.0).as_deref(), Some("i"));
}

#[test]
fn text_hits_where_its_letters_are() {
    assert_eq!(id(10.0, 130.0).as_deref(), Some("t"));
}

#[test]
fn inside_a_frame_is_empty_but_its_border_and_title_hit_it() {
    assert_eq!(id(200.0, 150.0), None);
    assert_eq!(id(-50.0, 100.0).as_deref(), Some("f"));
    assert_eq!(id(0.0, -60.0).as_deref(), Some("f"));
}

#[test]
fn extent_is_the_exact_box() {
    let doc = parse(BOARD).unwrap();
    assert_eq!(extent(&doc, &doc.items[1]), Some((0.0, 0.0, 100.0, 50.0)));
}

#[test]
fn hit_except_looks_under_the_skipped_item() {
    let doc = parse(BOARD).unwrap();
    assert_eq!(
        pliego_render::hit_except(&doc, 30.0, 20.0, 6.0, "top").map(|i| doc.items[i].id.as_str()),
        Some("a")
    );
}
