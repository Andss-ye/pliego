use pliego_core::parse;
use pliego_render::{PAPER, Renderer, View};
use tiny_skia::Pixmap;

const EXAMPLE: &str = include_str!("../../../examples/arquitectura.pliego");

fn ink_pixels(pixmap: &Pixmap) -> usize {
    let paper = [(PAPER >> 16) as u8, (PAPER >> 8) as u8, PAPER as u8];
    pixmap.data().chunks(4).filter(|p| p[..3] != paper).count()
}

#[test]
fn nothing_in_view_paints_only_paper() {
    let doc = parse(EXAMPLE).unwrap();
    let mut pixmap = Pixmap::new(200, 100).unwrap();
    let shown = Renderer::default().render(
        &doc,
        &mut pixmap,
        View {
            x: 10_000.0,
            y: 10_000.0,
            zoom: 1.0,
        },
    );
    assert_eq!(shown, 0);
    assert_eq!(ink_pixels(&pixmap), 0);
}

#[test]
fn same_board_draws_the_same_pixels() {
    let doc = parse(EXAMPLE).unwrap();
    let draw = || {
        let mut pixmap = Pixmap::new(600, 300).unwrap();
        Renderer::default().render(
            &doc,
            &mut pixmap,
            View {
                x: 0.0,
                y: 0.0,
                zoom: 0.5,
            },
        );
        pixmap.data().to_vec()
    };
    assert_eq!(draw(), draw());
}
