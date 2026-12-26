//! Read-only view for both passes of 0.7 snapshot translation. Keep every
//! wire word in the original snapshot for CRC checks, deltas and native clips.
use super::{SIZES, Snapshot};

pub(super) struct Objects<'a>(pub &'a Snapshot);

impl<'a> Objects<'a> {
    pub fn first(&self, kind: i32) -> Option<(i32, &'a [i32])> {
        self.of_kind(kind).next()
    }
    pub fn of_kind(&self, kind: i32) -> impl Iterator<Item = (i32, &'a [i32])> {
        self.0
            .objects(kind)
            .filter(move |&(id, v)| valid(kind, id, v))
    }
    pub fn get(&self, kind: i32, id: i32) -> Option<&'a [i32]> {
        self.0.get(kind, id).filter(|v| valid(kind, id, v))
    }
    pub fn iter(&self) -> impl Iterator<Item = (i32, i32, &'a [i32])> {
        self.0.items.iter().filter_map(|(&key, data)| {
            let (kind, id) = (key >> 16, key & 65535);
            valid(kind, id, data).then_some((kind, id, data.as_slice()))
        })
    }
}

// Ranges and flag masks from datasrc/seven/network.py. UUID objects have
// independent, versioned layouts and are decoded by the extension readers.
fn valid(kind: i32, id: i32, v: &[i32]) -> bool {
    if let Some(&size) = SIZES.get(kind as usize)
        && size != 0
        && v.len() != size
    {
        return false;
    }
    match kind {
        0 => (0x4000..=0x7fff).contains(&id) && v.len() == 4,
        2 => (0..6).contains(&v[4]) && v[5] >= 0,
        3 => v[4] >= 0,
        4 => (0..8).contains(&v[2]),
        5 => (0..=1).contains(&v[2]),
        6 => v[0] >= 0 && v[1] & !63 == 0 && v[2] >= 0,
        7 | 15 | 17..=19 | 0x4000..=0x7fff => true,
        8 => v[..2].iter().all(|n| (-3..128).contains(n)) && v[2] >= 0 && v[3] >= 0,
        9 | 10 => {
            id < 128
                && v[0] >= 0
                && (-1..=1).contains(&v[6])
                && (0..=3).contains(&v[7])
                && (-1..128).contains(&v[8])
                && (-1..=5).contains(&v[9])
                && v[10] >= 0
                && (kind == 9
                    || ((0..=10).contains(&v[15])
                        && (0..=10).contains(&v[16])
                        && (-1..6).contains(&v[18])
                        && (0..6).contains(&v[19])
                        && v[20] >= 0
                        && v[21] & !31 == 0))
        }
        11 => id < 128 && v[0] & !255 == 0,
        12 => (0..4).contains(&v[0]) && (-1..128).contains(&v[1]),
        13 => {
            id < 128
                && (0..=1).contains(&v[0])
                && (-1..=1).contains(&v[1])
                && v[46..52].iter().all(|n| (0..=1).contains(n))
        }
        14 => v[0] & !15 == 0 && v[1..].iter().all(|&n| n >= 0),
        20 => (0..128).contains(&v[2]),
        21 => (0..41).contains(&v[2]),
        22 => {
            (0..128).contains(&v[2])
                && (0..=9).contains(&v[4])
                && (0..=9).contains(&v[5])
                && (0..=1).contains(&v[6])
        }
        23 => id < 128 && matches!(v, [start] if *start >= 0),
        24 => matches!(v, [best, 0..=3, 0..=7] if *best >= -1),
        _ => false,
    }
}
