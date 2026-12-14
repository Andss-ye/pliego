use pliego_core::parse;
use pliego_render::{contrast, label_color_of};

#[test]
fn labels_on_filled_shapes_are_readable_in_every_color() {
    for color in ["black", "grey", "red", "orange", "yellow", "green", "blue", "violet"] {
        for fill in ["none", "semi", "solid", "hachure"] {
            for bg in ["", " bg=black", " bg=blue", " bg=violet", " bg=yellow", " bg=#333333"] {
                let doc = parse(&format!(
                    "pliego 1\nbox a \"x\" 0 0 100 50 color={color} fill={fill}{bg}\n"
                ))
                .unwrap();
                let (text, back) = label_color_of(&doc, &doc.items[0]);
                assert!(
                    contrast(text, back) >= 4.5,
                    "{color} {fill}{bg}: {:.2}",
                    contrast(text, back)
                );
            }
        }
    }
}

#[test]
fn a_readable_stroke_color_is_kept_and_a_chosen_text_color_wins() {
    let doc = parse(
        "pliego 1\nbox a \"x\" 0 0 100 50 color=blue\nbox b \"x\" 0 0 100 50 color=blue fill=solid text=yellow\n",
    )
    .unwrap();
    assert_eq!(label_color_of(&doc, &doc.items[0]).0, 0x1971c2);
    assert_eq!(label_color_of(&doc, &doc.items[1]).0, 0xe8b10b);
}
