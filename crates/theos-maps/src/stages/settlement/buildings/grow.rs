//! Landmark plots (spec §5.11): a landmark merges its parcel with neighbours along the same
//! street until the area reaches its minimum, instead of scaling a house.
//!
//! The working list keeps every parcel at its index while landmarks are placed: a merge marks
//! its members dead and appends the merged plot; [`Plots::finish`] puts each merged plot where
//! its first member stood, so the list keeps the order of `parcels`.

use crate::kernels::geometry::lattice::{dist2, twice_area_of};
use crate::kernels::geometry::overlay;
use crate::stages::settlement::values::{Parcel, ParcelUse};

use super::plots::{middle, touch};

/// The parcels while landmarks are placed.
pub(super) struct Plots {
    /// Every parcel, merged plots appended.
    pub parcels: Vec<Parcel>,
    /// Whether a parcel is still in the list (false for the members of a merge).
    alive: Vec<bool>,
    /// For a merged plot, the index of its first member.
    first: Vec<Option<usize>>,
    /// For a merged plot, its members.
    members: Vec<Vec<usize>>,
}

/// Why a plot could not grow: the largest area it reached, twice the area in square units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stunted {
    /// Twice the largest area reached.
    pub reached2: i128,
}

impl Plots {
    /// The working list of `parcels`.
    pub fn new(parcels: Vec<Parcel>) -> Self {
        let n = parcels.len();
        Self {
            parcels,
            alive: vec![true; n],
            first: vec![None; n],
            members: vec![Vec::new(); n],
        }
    }

    /// Whether parcel `k` is a house plot still free for a landmark.
    pub fn free_house(&self, k: usize) -> bool {
        self.alive[k] && self.parcels[k].use_ == ParcelUse::House
    }

    /// The indices of the free house plots.
    pub fn houses(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.parcels.len()).filter(|&k| self.free_house(k))
    }

    /// The free house plots that make parcel `seed` reach `target2` (twice the area, square
    /// units): `seed` and, one at a time, the free house plot of the same street and block that
    /// shares an edge with the group and lies nearest `seed` (box middles, ties by index).
    ///
    /// # Errors
    /// [`Stunted`] when no neighbour is left before the area is reached.
    pub fn grow(&self, seed: usize, target2: i128) -> Result<Vec<usize>, Stunted> {
        let at = &self.parcels[seed];
        let origin = middle(&at.polygon);
        let mut group = vec![seed];
        let mut area2 = twice_area_of(&at.polygon);
        let mut pool: Vec<usize> = self
            .houses()
            .filter(|&k| {
                k != seed
                    && self.parcels[k].street == at.street
                    && self.parcels[k].block == at.block
            })
            .collect();
        while area2 < target2 {
            let next = pool
                .iter()
                .copied()
                .filter(|&k| {
                    group
                        .iter()
                        .any(|&g| touch(&self.parcels[g].polygon, &self.parcels[k].polygon))
                })
                .min_by_key(|&k| {
                    let d = match (origin, middle(&self.parcels[k].polygon)) {
                        (Some(a), Some(b)) => dist2(a, b),
                        _ => i128::MAX,
                    };
                    (d, k)
                });
            let Some(next) = next else {
                return Err(Stunted { reached2: area2 });
            };
            pool.retain(|&k| k != next);
            group.push(next);
            area2 += twice_area_of(&self.parcels[next].polygon);
        }
        Ok(group)
    }

    /// Merges `group` into one landmark plot; its index, or `None` when the members do not
    /// join into one polygon (nothing changes then).
    pub fn merge(&mut self, group: &[usize]) -> Option<usize> {
        let (&head, rest) = group.split_first()?;
        let mut polygon = vec![self.parcels[head].polygon.clone()];
        let others: Vec<_> = rest
            .iter()
            .map(|&k| self.parcels[k].polygon.clone())
            .collect();
        if !others.is_empty() {
            polygon = overlay::union(&polygon, &others);
        }
        let [polygon] = <[_; 1]>::try_from(polygon).ok()?;
        let parcel = Parcel {
            polygon,
            use_: ParcelUse::Landmark,
            street: self.parcels[head].street,
            block: self.parcels[head].block,
        };
        for &k in group {
            self.alive[k] = false;
        }
        self.parcels.push(parcel);
        self.alive.push(true);
        self.first.push(group.iter().copied().min());
        self.members.push(group.to_vec());
        Some(self.parcels.len() - 1)
    }

    /// Undoes the merge that made plot `merged`, the last one made: its members are house plots
    /// again. Any other index changes nothing.
    pub fn unmerge(&mut self, merged: usize) {
        if merged + 1 != self.parcels.len() || self.first[merged].is_none() {
            return;
        }
        for &k in &self.members[merged] {
            self.alive[k] = true;
        }
        self.parcels.pop();
        self.alive.pop();
        self.first.pop();
        self.members.pop();
    }

    /// The final list in the order of `parcels`, with the new index of every working index
    /// (`None` for a member of a merge).
    pub fn finish(self) -> (Vec<Parcel>, Vec<Option<usize>>) {
        let n = self.alive.len();
        // What stands at each working index of the final order: the parcel itself, the merged
        // plot whose first member it was, or nothing.
        let mut at: Vec<Option<usize>> = (0..n)
            .map(|k| (self.alive[k] && self.first[k].is_none()).then_some(k))
            .collect();
        for (merged, first) in self.first.iter().enumerate() {
            if let Some(f) = first {
                at[*f] = Some(merged);
            }
        }
        let mut index = vec![None; n];
        let mut slots: Vec<Option<Parcel>> = self.parcels.into_iter().map(Some).collect();
        let mut out = Vec::new();
        for j in at.into_iter().flatten() {
            if let Some(parcel) = slots[j].take() {
                index[j] = Some(out.len());
                out.push(parcel);
            }
        }
        (out, index)
    }
}
