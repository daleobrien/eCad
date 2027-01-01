//! What a pin or gate swap does to copper already on the pads it moves
//! (P6, see [`crate::swaps`]). Tracks carry no net of their own: a pad
//! moved to another net takes the copper joined to it along, so a track
//! from it to a pad that stays would join the two nets. That copper goes
//! with the swap: each run of tracks and vias from a moved pad that
//! reaches a pad not moving with it, up to that pad. Copper reaching only
//! pads that move together (a dangling stub, the vias joining a twin's pad
//! to the pad under it) stays, on the pads' new net.

use std::collections::{HashMap, HashSet};

use crate::board_copper::BoardCopper;

/// The most pieces of copper in a moved pad's islands worth looking
/// through: past it (a ground net's) the pad isn't moved.
const MOST: usize = 600;

/// What holds the pads of one pin.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Held {
    /// Nothing joins them to a pad that stays.
    Free,
    /// Copper joins them to pads that stay: the tracks and vias that go,
    /// as item indices (tracks, then vias, after the pads, as in
    /// [`BoardCopper::group`]). Empty when only a pour joins them, whose
    /// fill follows the new net.
    Routed(Vec<usize>),
    /// Their islands hold more than [`MOST`] pieces of copper.
    Big,
}

/// What holds `unit`, the pads (indices into [`BoardCopper::pads`]) of a
/// pin that move to a new net together. `islands` lists each group's
/// items.
pub(crate) fn held(
    copper: &BoardCopper,
    islands: &HashMap<usize, Vec<usize>>,
    unit: &[usize],
) -> Held {
    let moving: HashSet<usize> = unit.iter().copied().collect();
    let groups: HashSet<usize> = unit.iter().map(|&i| copper.group[i]).collect();
    let items: Vec<usize> = groups
        .iter()
        .flat_map(|g| islands.get(g).into_iter().flatten().copied())
        .collect();
    if items.len() > MOST {
        return Held::Big;
    }
    let pads = copper.pads.len();
    let staying: Vec<usize> = items
        .iter()
        .copied()
        .filter(|&k| k < pads && !moving.contains(&k))
        .collect();
    if staying.is_empty() {
        return Held::Free;
    }
    let pieces: Vec<usize> = items.iter().copied().filter(|&k| k >= pads).collect();
    // Each run of copper from a moved pad, through tracks and vias only.
    let mut seen: HashSet<usize> = HashSet::new();
    let mut rip = Vec::new();
    for &start in &pieces {
        if seen.contains(&start) || !unit.iter().any(|&u| copper.touch(start, u)) {
            continue;
        }
        seen.insert(start);
        let mut run = vec![start];
        let mut next = 0;
        while next < run.len() {
            let at = run[next];
            next += 1;
            for &other in &pieces {
                if !seen.contains(&other) && copper.touch(at, other) {
                    seen.insert(other);
                    run.push(other);
                }
            }
        }
        if run
            .iter()
            .any(|&k| staying.iter().any(|&p| copper.touch(k, p)))
        {
            rip.extend(run);
        }
    }
    rip.sort_unstable();
    Held::Routed(rip)
}

/// Give `unit`'s pads a group of their own in `group` (as
/// [`BoardCopper::group`]), as though the copper joining them to the rest
/// were gone; the rest keeps its group, named by an item of its own.
pub(crate) fn detach(group: &mut [usize], unit: &[usize]) {
    let Some(&name) = unit.first() else {
        return;
    };
    let moving: HashSet<usize> = unit.iter().copied().collect();
    let named: HashSet<usize> = unit.iter().map(|&i| group[i]).collect();
    for old in named.into_iter().filter(|g| moving.contains(g)) {
        let rest: Vec<usize> = (0..group.len())
            .filter(|&k| group[k] == old && !moving.contains(&k))
            .collect();
        if let Some(&new) = rest.first() {
            for k in rest {
                group[k] = new;
            }
        }
    }
    for &i in unit {
        group[i] = name;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detached_pad_leaves_its_island_named_by_another() {
        // Pads 0 and 1 joined by track 2, the group named 0.
        let mut group = vec![0, 0, 0, 3];
        detach(&mut group, &[0]);
        assert_eq!(group, vec![0, 1, 1, 3]);
        let mut group = vec![2, 2, 2, 3];
        detach(&mut group, &[1]);
        assert_eq!(group, vec![2, 1, 2, 3]);
    }
}
