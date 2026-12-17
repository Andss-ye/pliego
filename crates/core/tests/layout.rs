use pliego_core::{Shape, add, parse};

const BASE: &str = "pliego 1\n# capa de entrada\nbox api \"API\" 0 0 160 80\n";

fn rect(text: &str, id: &str) -> (f32, f32, f32, f32) {
    let doc = parse(text).unwrap();
    match doc.items.iter().find(|i| i.id == id).unwrap().shape {
        Shape::Rect { x, y, w, h, .. } => (x, y, w, h),
        _ => panic!("{id} no es una forma"),
    }
}

#[test]
fn right_of_places_beside_with_a_gap_and_same_center() {
    let added = add(BASE, "box db \"DB\" right-of=api").unwrap();
    assert_eq!(rect(&added.text, "db"), (300.0, 0.0, 160.0, 80.0));
    assert_eq!(added.ids, ["db"]);
}

#[test]
fn below_centers_under_the_anchor() {
    let added = add(BASE, "box q \"Q\" below=api").unwrap();
    assert_eq!(rect(&added.text, "q"), (0.0, 160.0, 160.0, 80.0));
}

#[test]
fn an_occupied_spot_moves_further_in_the_same_direction() {
    let base = format!("{BASE}box other 300 0 160 80\n");
    let added = add(&base, "box db right-of=api").unwrap();
    assert_eq!(rect(&added.text, "db").0, 600.0);
}

#[test]
fn without_a_hint_new_shapes_flow_right_and_start_below_the_board() {
    let added = add(BASE, "box a \"A\"\nbox b \"B\"").unwrap();
    assert_eq!(rect(&added.text, "a"), (0.0, 160.0, 160.0, 80.0));
    assert_eq!(rect(&added.text, "b"), (300.0, 160.0, 160.0, 80.0));
}

#[test]
fn an_empty_board_starts_at_the_origin() {
    let added = add("pliego 1\n", "box a").unwrap();
    assert_eq!(rect(&added.text, "a"), (0.0, 0.0, 160.0, 80.0));
}

#[test]
fn a_long_label_makes_the_shape_wider() {
    let added = add(BASE, "box s \"Servicio de notificaciones push\" right-of=api").unwrap();
    assert!(rect(&added.text, "s").2 > 300.0);
}

#[test]
fn explicit_coordinates_are_kept() {
    let added = add(BASE, "box z 500 500 10 10").unwrap();
    assert_eq!(rect(&added.text, "z"), (500.0, 500.0, 10.0, 10.0));
}

#[test]
fn arrows_without_id_get_a_free_one() {
    let base = format!("{BASE}box db 300 0 160 80\narrow a1 api -> db\n");
    let added = add(&base, "arrow db -> api \"respuesta\"\narrow api -> db").unwrap();
    assert_eq!(added.ids, ["a2", "a3"]);
    assert!(parse(&added.text).is_ok());
}

#[test]
fn existing_text_and_comments_stay_as_they_were() {
    let added = add(BASE, "box db right-of=api").unwrap();
    assert!(added.text.starts_with(BASE));
}

#[test]
fn an_anchor_can_be_a_shape_added_in_the_same_input() {
    let added = add(BASE, "box a right-of=api\nbox b below=a").unwrap();
    assert_eq!(rect(&added.text, "b"), (300.0, 160.0, 160.0, 80.0));
}

#[test]
fn errors_name_the_input_line() {
    let err = add(BASE, "box a right-of=api\nbox b right-of=nada").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("nada"), "{}", err.message);

    let err = add(BASE, "box api \"otra\"").unwrap_err();
    assert_eq!(err.line, 1);
    assert!(err.message.contains("duplicate"), "{}", err.message);

    let err = add(BASE, "\narrow api -> fantasma").unwrap_err();
    assert_eq!(err.line, 2);
}

#[test]
fn a_frame_around_shapes_wraps_them_with_air() {
    let added = add(BASE, "box db right-of=api\nframe f \"Backend\" around=api,db").unwrap();
    assert_eq!(rect(&added.text, "f"), (-40.0, -40.0, 540.0, 160.0));
}

#[test]
fn a_frame_is_not_the_anchor_of_the_next_shape() {
    let added = add("pliego 1\n", "frame f \"Grupo\"\nbox a").unwrap();
    let (fx, fy, _, fh) = rect(&added.text, "f");
    let (ax, ay, ..) = rect(&added.text, "a");
    assert_eq!((ax, ay), (fx, fy + fh + 80.0));
}

#[test]
fn around_needs_known_shapes() {
    let err = add(BASE, "frame f around=api,nada").unwrap_err();
    assert!(err.message.contains("nada"), "{}", err.message);
}

#[test]
fn a_shape_beside_something_inside_a_frame_stays_inside_it() {
    let base = "pliego 1\nbox api 0 0 160 80\nframe f -40 -40 800 160\n";
    let added = add(base, "box db right-of=api").unwrap();
    assert_eq!(rect(&added.text, "db"), (300.0, 0.0, 160.0, 80.0));
}

#[test]
fn bigger_letters_make_bigger_shapes() {
    let m = add(BASE, "box m \"Arquitectura de pagos\" below=api").unwrap();
    let xl = add(BASE, "box xl \"Arquitectura de pagos\" below=api size=xl").unwrap();
    assert!(rect(&xl.text, "xl").2 > rect(&m.text, "m").2 * 1.6);
    let text = add(
        BASE,
        "text t \"Arquitectura de pagos\" below=api size=xl\nbox b right-of=t",
    )
    .unwrap();
    let doc = parse(&text.text).unwrap();
    let Shape::Text { x, .. } = doc.items.iter().find(|i| i.id == "t").unwrap().shape else {
        panic!()
    };
    // 21 letras de 40 px a 0,55 de ancho: el texto llega a x + 462.
    assert!(rect(&text.text, "b").0 >= x + 462.0, "{}", text.text);
}
