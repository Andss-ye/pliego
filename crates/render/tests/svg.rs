use pliego_core::parse;
use pliego_render::{PAPER, board_bounds, svg};

const EXAMPLE: &str = include_str!("../../../examples/architecture.pliego");

/// Lee los cuatro números del atributo viewBox.
fn view_box(svg: &str) -> Vec<f32> {
    let rest = svg.split("viewBox=\"").nth(1).expect("hay viewBox");
    rest.split('"')
        .next()
        .unwrap()
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect()
}

fn padded(b: (f32, f32, f32, f32)) -> Vec<f32> {
    vec![b.0 - 20.0, b.1 - 20.0, b.2 - b.0 + 40.0, b.3 - b.1 + 40.0]
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02)
}

#[test]
fn una_caja_da_un_svg_con_su_caja() {
    let doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
    let out = svg(&doc, None).unwrap();
    assert!(out.starts_with("<svg"));
    assert!(out.contains(&format!("fill=\"#{PAPER:06x}\"")));
    assert!(close(&view_box(&out), &padded(board_bounds(&doc).unwrap())));
    assert!(out.contains("<path"));
}

#[test]
fn only_limita_la_caja() {
    let both = parse("pliego 1\nbox a 0 0 100 50\nbox b 2000 900 100 50\n").unwrap();
    let only_b = parse("pliego 1\nbox b 2000 900 100 50\n").unwrap();
    let out = svg(&both, Some(&["b".to_string()])).unwrap();
    assert!(close(&view_box(&out), &padded(board_bounds(&only_b).unwrap())));
    assert!(svg(&both, Some(&["nada".to_string()])).is_none());
}

#[test]
fn el_ejemplo_esta_bien_formado() {
    let out = svg(&parse(EXAMPLE).unwrap(), None).unwrap();
    assert_eq!(out.matches("<svg").count(), 1);
    assert!(out.trim_end().ends_with("</svg>"));
    assert!(!out.contains('&'));
    assert_eq!(out.matches('<').count(), out.matches('>').count());
    if let Ok(path) = std::env::var("PLIEGO_SVG") {
        std::fs::write(path, &out).unwrap();
    }
}

#[test]
fn la_etiqueta_se_dibuja_como_letras() {
    let sin = svg(&parse("pliego 1\nbox a 0 0 200 80\n").unwrap(), None).unwrap();
    let con = svg(&parse("pliego 1\nbox a \"Hola\" 0 0 200 80\n").unwrap(), None).unwrap();
    assert!(con.matches("<path").count() > sin.matches("<path").count());
}

#[test]
fn tablero_vacio_no_da_svg() {
    assert!(svg(&parse("pliego 1\n").unwrap(), None).is_none());
}
