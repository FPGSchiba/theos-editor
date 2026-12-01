//! The pieces of a block made disjoint: every parcel edge comes from one arrangement.
//!
//! The strips, their plots and the inner rest are sliced in separate overlay calls, and each call
//! rounds the points it inserts to the lattice, which bends shared edges by up to a unit, so two
//! neighbouring pieces can overlap by a sliver. Here the block is sliced once by the rings of
//! all pieces (`overlay::slice`); each face of that arrangement goes to the piece it overlaps
//! most (ties to the earlier piece in the given order), a face that overlaps none (a sliver
//! between bent edges) to the piece it shares the longest edge with, and each piece's faces are
//! merged (`overlay::union`, which adds no point: faces meet along whole edges). Neighbouring
//! parcels then share their edges exactly.

use super::fronts::{Bounds, shared, twice_area_of};
use crate::kernels::geometry::lattice::{Point, Polygon};
use crate::kernels::geometry::overlay;

/// A piece and the street it faces.
pub(super) type Piece = (Polygon, Option<u32>);

/// The rings of `polygon` as closed paths.
fn rings(polygon: &Polygon) -> impl Iterator<Item = Vec<Point>> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .filter(|ring| !ring.is_empty())
        .map(|ring| {
            let mut path = ring.clone();
            path.push(ring[0]);
            path
        })
}

/// The piece of `pieces` (with their boxes) that `face` overlaps most, by twice the area.
fn owner(face: &Polygon, pieces: &[Piece], boxes: &[Bounds]) -> Option<usize> {
    let face_box = Bounds::of(face);
    let mut best: Option<(i128, usize)> = None;
    for (k, (piece, _)) in pieces.iter().enumerate() {
        if !boxes[k].touches(&face_box) {
            continue;
        }
        let both = overlay::intersection(std::slice::from_ref(face), std::slice::from_ref(piece));
        let area: i128 = both.iter().map(twice_area_of).sum();
        if area > 0 && best.is_none_or(|(a, _)| area > a) {
            best = Some((area, k));
        }
    }
    best.map(|(_, k)| k)
}

/// `pieces` as disjoint parcels inside `block`, in the order of `pieces`; a piece split in two by
/// the arrangement gives two parcels with its street, a piece left with no face gives none.
pub(super) fn partition(pieces: &[Piece], block: &Polygon) -> Vec<Piece> {
    let paths: Vec<Vec<Point>> = pieces.iter().flat_map(|(p, _)| rings(p)).collect();
    let boxes: Vec<Bounds> = pieces.iter().map(|(p, _)| Bounds::of(p)).collect();
    let mut owned: Vec<Vec<Polygon>> = vec![Vec::new(); pieces.len()];
    let mut orphans = Vec::new();
    for face in overlay::slice(std::slice::from_ref(block), &paths) {
        match owner(&face, pieces, &boxes) {
            Some(k) => owned[k].push(face),
            None => orphans.push(face),
        }
    }
    for orphan in orphans {
        let next = owned
            .iter()
            .enumerate()
            .map(|(k, faces)| {
                (
                    faces.iter().map(|f| shared(&orphan, f)).max().unwrap_or(0),
                    k,
                )
            })
            .filter(|&(len, _)| len > 0)
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        if let Some((_, k)) = next {
            owned[k].push(orphan);
        }
    }
    let mut out = Vec::new();
    for (faces, (_, street)) in owned.iter().zip(pieces) {
        if !faces.is_empty() {
            out.extend(overlay::union(faces, &[]).into_iter().map(|p| (p, *street)));
        }
    }
    out
}
