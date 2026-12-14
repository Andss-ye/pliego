//! Cambios del editor como operaciones: se aplican sobre el tablero que haya en el archivo,
//! no sobre una copia vieja, para no pisar lo que el agente escribió mientras tanto.

use std::collections::HashMap;

use crate::model::*;

/// Un cambio del tablero, en este orden: quitar ids, poner elementos (reemplazan al del mismo
/// id o van al final) e insertar elementos nuevos en una posición.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    pub remove: Vec<String>,
    pub put: Vec<Item>,
    /// Elementos nuevos con su posición (`usize::MAX`: al final). Nunca reemplazan: si su id
    /// ya está tomado, por ejemplo por algo que agregó el agente, reciben otro.
    pub insert: Vec<(usize, Item)>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.put.is_empty() && self.remove.is_empty() && self.insert.is_empty()
    }
}

/// Aplica `change` y devuelve el cambio que lo deshace.
pub fn apply(doc: &mut Doc, change: &Change) -> Change {
    let mut undo = Change::default();
    let start: HashMap<String, usize> = doc.items.iter().enumerate().map(|(i, it)| (it.id.clone(), i)).collect();
    let mut gone = Vec::new();
    for id in &change.remove {
        let (Some(&at), Some(now)) = (start.get(id), doc.items.iter().position(|i| &i.id == id)) else {
            continue;
        };
        gone.push((at, doc.items.remove(now)));
    }
    // Las flechas que apuntaban a lo quitado quedan sueltas en su centro.
    let centers: HashMap<String, (f32, f32)> = gone
        .iter()
        .map(|(_, it): &(usize, Item)| (it.id.clone(), center(it)))
        .collect();
    for item in &mut doc.items {
        let Shape::Arrow { from, to } = &item.shape else {
            continue;
        };
        let loose = |e: &End| matches!(e, End::Item(t) if centers.contains_key(t));
        if !loose(from) && !loose(to) {
            continue;
        }
        undo.put.push(item.clone());
        if let Shape::Arrow { from, to } = &mut item.shape {
            for end in [from, to] {
                if let End::Item(t) = end
                    && let Some(&(x, y)) = centers.get(t)
                {
                    *end = End::Point(x, y);
                }
            }
        }
    }
    gone.sort_by_key(|(at, _)| *at);
    undo.insert = gone;
    for item in &change.put {
        match doc.items.iter_mut().find(|i| i.id == item.id) {
            Some(old) => undo.put.push(std::mem::replace(old, item.clone())),
            None => {
                doc.items.push(item.clone());
                undo.remove.push(item.id.clone());
            }
        }
    }
    let mut inserts: Vec<&(usize, Item)> = change.insert.iter().collect();
    inserts.sort_by_key(|(at, _)| *at);
    for (at, item) in inserts {
        let mut item = item.clone();
        if doc.items.iter().any(|i| i.id == item.id) {
            item.id = free_id(doc, &item.id);
        }
        undo.remove.push(item.id.clone());
        doc.items.insert((*at).min(doc.items.len()), item);
    }
    undo
}

/// `base-2`, `base-3`…: el primero que no está tomado.
fn free_id(doc: &Doc, base: &str) -> String {
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| doc.items.iter().all(|i| &i.id != id))
        .expect("siempre hay un id libre")
}

fn center(item: &Item) -> (f32, f32) {
    match &item.shape {
        Shape::Rect { x, y, w, h, .. } => (x + w / 2.0, y + h / 2.0),
        Shape::Text { x, y } => (*x, *y),
        Shape::Path { points, .. } => points.first().copied().unwrap_or_default(),
        Shape::Arrow { .. } => (0.0, 0.0),
    }
}
