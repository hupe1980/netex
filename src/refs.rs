//! Objects and references as fixed-size hashes instead of text. The key is random per run, so nobody can craft colliding
//! identifiers. Among a hundred million objects, a chance collision happens once in thousands of deliveries.

use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasher, BuildHasherDefault, Hasher, RandomState},
    sync::Arc,
};

/// Passes values through that are hashes already.
#[derive(Default)]
pub(crate) struct Keep(u64);

impl Hasher for Keep {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 ^= value;
    }

    fn write_u32(&mut self, value: u32) {
        self.0 ^= u64::from(value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }

    fn write_u8(&mut self, value: u8) {
        self.0 ^= u64::from(value) << 60;
    }

    fn write_isize(&mut self, value: isize) {
        self.0 ^= (value as u64) << 60;
    }
}

pub(crate) type Map<K, V> = HashMap<K, V, BuildHasherDefault<Keep>>;
type Set<K> = HashSet<K, BuildHasherDefault<Keep>>;

/// Turns text into hashes.
#[derive(Clone)]
pub(crate) struct Hash {
    key: RandomState,
    /// Nearly all objects of a document have one version.
    last: (String, u32),
}

/// No version stated.
const NONE: u32 = 0;
/// `any`, the standard's word for an object without versions.
const ANY: u32 = 1;

impl Hash {
    pub(crate) fn new(key: RandomState) -> Self {
        Self { key, last: (String::new(), NONE) }
    }

    pub(crate) fn text(&self, text: &str) -> u64 {
        let mut hasher = self.key.build_hasher();
        hasher.write(text.as_bytes());
        hasher.finish()
    }

    pub(crate) fn version(&mut self, version: &str) -> u32 {
        if version == self.last.0 {
            return self.last.1;
        }
        let hash = match version {
            "any" => ANY,
            _ => (self.text(version) as u32).max(ANY + 1),
        };
        self.last.0.clear();
        self.last.0.push_str(version);
        self.last.1 = hash;
        hash
    }
}

/// Names of elements as numbers, so that a reference does not need its text.
#[derive(Default)]
pub(crate) struct Names {
    numbers: Map<u64, u32>,
    names: Vec<Arc<str>>,
}

impl Names {
    /// The standard has about a thousand names. A document that makes up others must not fill the memory.
    const MOST: usize = 10_000;

    pub(crate) fn number(&mut self, hash: u64, name: &str) -> u32 {
        if let Some(number) = self.numbers.get(&hash) {
            return *number;
        }
        if self.names.len() >= Self::MOST || name.len() > 100 {
            return u32::MAX;
        }
        let number = self.names.len() as u32;
        self.names.push(name.into());
        self.numbers.insert(hash, number);
        number
    }

    pub(crate) fn name(&self, number: u32) -> Arc<str> {
        self.names.get(number as usize).cloned().unwrap_or_else(|| "others".into())
    }
}

/// How a reference names its object.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum How {
    /// With `version`: the object is part of the delivery.
    Inside,
    /// With `versionRef` or without a version: the object may lie outside.
    Outside,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Target {
    pub(crate) id: u64,
    pub(crate) version: u32,
    pub(crate) how: How,
}

/// The objects of one document.
#[derive(Default)]
pub(crate) struct Objects {
    /// The first object of each identifier: version and kind.
    first: Map<u64, (u32, u32)>,
    /// Further ones: identifiers with version, and with version and kind.
    versions: Set<(u64, u32)>,
    kinds: Set<(u64, u32, u32)>,
}

impl Objects {
    pub(crate) fn clear(&mut self) {
        // One large document must not make every later one pay for its table.
        if self.first.capacity() > 1 << 16 {
            *self = Self::default();
        } else {
            self.first.clear();
            self.versions.clear();
            self.kinds.clear();
        }
    }

    /// Adds an object; `false` if one of its kind, identifier and version is there. The kind includes what else the
    /// schema counts as part of the key, such as `order`. Like the schema, it does not compare objects without a version.
    pub(crate) fn add(&mut self, id: u64, version: u32, kind: u32) -> bool {
        match self.first.entry(id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert((version, kind));
                true
            }
            std::collections::hash_map::Entry::Occupied(entry) => {
                let known = *entry.get() == (version, kind) || {
                    self.versions.insert((id, version));
                    !self.kinds.insert((id, version, kind))
                };
                !known || version == NONE
            }
        }
    }

    pub(crate) fn has_id(&self, id: u64) -> bool {
        self.first.contains_key(&id)
    }

    pub(crate) fn resolves(&self, target: Target) -> bool {
        let Some((first, _)) = self.first.get(&target.id) else { return false };
        target.how == How::Outside
            || fits(target.version, *first)
            || [target.version, NONE, ANY]
                .iter()
                .any(|version| self.versions.contains(&(target.id, *version)))
    }
}

fn fits(named: u32, defined: u32) -> bool {
    named == defined || named <= ANY || defined <= ANY
}

const RUN: usize = 1 << 20;

/// The objects of all documents that others may name, in sorted runs of twelve bytes each.
#[derive(Default)]
pub(crate) struct Known {
    runs: Vec<Box<[[u32; 3]]>>,
    open: Vec<[u32; 3]>,
}

impl Known {
    pub(crate) fn add(&mut self, id: u64, version: u32) {
        self.open.push(pack(id, version));
        if self.open.len() >= RUN {
            self.close();
        }
    }

    /// Ends the run being written.
    pub(crate) fn close(&mut self) {
        self.open.sort_unstable();
        self.open.dedup();
        if !self.open.is_empty() {
            self.runs.push(self.open.as_slice().into());
            self.open.clear();
        }
    }

    pub(crate) fn has_id(&self, id: u64) -> bool {
        let first = pack(id, 0);
        self.runs.iter().any(|run| {
            let at = run.partition_point(|entry| *entry < first);
            matches!((run.get(at), first), (Some([a, b, _]), [x, y, _]) if *a == x && *b == y)
        })
    }

    pub(crate) fn resolves(&self, target: Target) -> bool {
        if target.how == How::Outside || target.version <= ANY {
            return self.has_id(target.id);
        }
        [target.version, NONE, ANY]
            .iter()
            .any(|version| self.runs.iter().any(|run| run.binary_search(&pack(target.id, *version)).is_ok()))
    }
}

fn pack(id: u64, version: u32) -> [u32; 3] {
    [(id >> 32) as u32, id as u32, version]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: u64, version: u32, how: How) -> Target {
        Target { id, version, how }
    }

    #[test]
    fn objects_are_found_by_identifier_and_version() {
        let mut objects = Objects::default();
        assert!(objects.add(1, 7, 100));
        assert!(!objects.add(1, 7, 100), "the same again");
        assert!(objects.add(1, 7, 200), "another kind");
        assert!(!objects.add(1, 7, 200));
        assert!(objects.add(1, 8, 100), "another version");
        assert!(!objects.add(1, 8, 100));
        assert!(objects.add(2, NONE, 100) && objects.add(2, NONE, 100), "without a version");
        for version in [7, 8, ANY] {
            assert!(objects.resolves(target(1, version, How::Inside)));
        }
        assert!(!objects.resolves(target(1, 9, How::Inside)));
        assert!(objects.resolves(target(1, 9, How::Outside)));
        assert!(objects.resolves(target(2, 9, How::Inside)), "an object without a version fits any");
        assert!(!objects.resolves(target(3, 7, How::Outside)));
    }

    #[test]
    fn known_objects_are_found_in_every_run() {
        let mut known = Known::default();
        for id in 0..(RUN as u64 * 2 + 10) {
            known.add(id << 20, 7);
        }
        known.add(5, ANY);
        known.close();
        assert_eq!(known.runs.len(), 3);
        for id in [0, 1 << 20, (RUN as u64 * 2 + 9) << 20] {
            assert!(known.has_id(id) && known.resolves(target(id, 7, How::Inside)));
            assert!(!known.resolves(target(id, 8, How::Inside)));
            assert!(!known.has_id(id + 1));
        }
        assert!(known.resolves(target(5, 9, How::Inside)));
        assert!(!known.has_id(6));
    }

    #[test]
    fn versions_are_told_apart() {
        let mut hash = Hash::new(RandomState::new());
        assert_eq!(hash.version("any"), ANY);
        let one = hash.version("1");
        assert!(one > ANY && one == hash.version("1") && one != hash.version("2"));
    }
}
