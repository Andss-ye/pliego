use pliego_core::{Align, parse};
use pliego_render::{label_align, label_box};

const BOARD: &str = "pliego 1\nbox a \"API\" 0 0 300 150\nframe f \"G\" 0 300 100 100\nbox b 0 500 10 10\n";

fn size(b: (f32, f32, f32, f32)) -> (f32, f32) {
    (b.2 - b.0, b.3 - b.1)
}

#[test]
fn a_preset_keeps_its_margin_and_a_free_point_stays_inside() {
    let doc = parse(BOARD).unwrap();
    let item = &doc.items[0];
    let tl = label_box(item).unwrap();
    assert!(tl.0 > 100.0 && tl.0 < 200.0, "centrado por defecto: {tl:?}");

    let mut item = item.clone();
    item.look.align = Align::TOP_LEFT;
    let b = label_box(&item).unwrap();
    assert_eq!((b.0, b.1), (12.0, 12.0));
    item.look.align = Align::BOTTOM_RIGHT;
    let b = label_box(&item).unwrap();
    assert_eq!((b.2, b.3), (288.0, 138.0));
    item.look.align = Align { x: 0.25, y: 0.75 };
    let (w, h) = size(b);
    let f = label_box(&item).unwrap();
    assert!((f.0 - (12.0 + (276.0 - w) * 0.25)).abs() < 0.01);
    assert!((f.1 - (12.0 + (126.0 - h) * 0.75)).abs() < 0.01);
}

#[test]
fn frames_and_unlabelled_shapes_have_no_label_box() {
    let doc = parse(BOARD).unwrap();
    assert!(label_box(&doc.items[1]).is_none());
    assert!(label_box(&doc.items[2]).is_none());
}

#[test]
fn label_align_is_the_inverse_of_label_box_and_clamps() {
    let doc = parse(BOARD).unwrap();
    let mut item = doc.items[0].clone();
    item.look.align = Align { x: 0.3, y: 0.6 };
    let b = label_box(&item).unwrap();
    let a = label_align(&item, b.0, b.1).unwrap();
    assert!((a.x - 0.3).abs() < 1e-3 && (a.y - 0.6).abs() < 1e-3);
    assert_eq!(label_align(&item, -500.0, 900.0).unwrap(), Align { x: 0.0, y: 1.0 });
}

#[test]
fn the_bounds_cover_a_label_wider_than_its_box() {
    let doc = parse("pliego 1\nbox a \"a fairly long label here\" 300 20 60 40\n").unwrap();
    let b = pliego_render::bounds(&doc, &doc.items[0]).unwrap();
    let t = label_box(&doc.items[0]).unwrap();
    assert!(b.0 <= t.0 && b.2 >= t.2, "bordes {b:?} texto {t:?}");
}

#[test]
fn the_bounds_cover_a_tall_arrow_label_and_a_long_frame_title() {
    let doc = parse("pliego 1\narrow x 0,0 -> 300,0 \"uno\\ndos\\ntres\\ncuatro\"\nframe f \"un título de marco muy pero muy largo\" 0 200 40 40\n").unwrap();
    let arrow = pliego_render::bounds(&doc, &doc.items[0]).unwrap();
    assert!(arrow.3 - arrow.1 > 100.0, "cuatro líneas: {arrow:?}");
    let frame = pliego_render::bounds(&doc, &doc.items[1]).unwrap();
    assert!(frame.2 > 200.0, "el título se sale del marco: {frame:?}");
}

#[test]
fn a_label_that_fills_its_box_cannot_be_moved() {
    let doc = parse("pliego 1\nbox a \"Database\" 0 0 80 40\nbox b \"DB\" 0 0 300 200\n").unwrap();
    assert!(!pliego_render::label_movable(&doc.items[0]));
    assert!(pliego_render::label_movable(&doc.items[1]));
    let frame = parse("pliego 1\nframe f \"Backend\" 0 0 300 200\n").unwrap();
    assert!(!pliego_render::label_movable(&frame.items[0]));
    assert_eq!(label_align(&frame.items[0], 10.0, 10.0), None);
}
