use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Counts what is going on at the same time, for each key and in all.
pub(crate) struct Places<K> {
    each: usize,
    in_all: usize,
    taken: Mutex<HashMap<K, usize>>,
}

/// It is free again when this is dropped.
pub(crate) struct Place<K: Eq + Hash> {
    places: Arc<Places<K>>,
    key: K,
}

impl<K: Copy + Eq + Hash> Places<K> {
    pub fn new(each: usize, in_all: usize) -> Arc<Self> {
        Arc::new(Self {
            each,
            in_all,
            taken: Mutex::default(),
        })
    }

    /// `None` if there is none left.
    pub fn enter(self: &Arc<Self>, key: K) -> Option<Place<K>> {
        let mut taken = self.taken();
        let all: usize = taken.values().sum();
        let own = taken.entry(key).or_default();
        if *own < self.each && all < self.in_all {
            *own = own.saturating_add(1);
            return Some(Place {
                places: Arc::clone(self),
                key,
            });
        }
        if *own == 0 {
            taken.remove(&key);
        }
        None
    }
}

impl<K: Eq + Hash> Places<K> {
    fn taken(&self) -> MutexGuard<'_, HashMap<K, usize>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<K: Eq + Hash> Drop for Place<K> {
    fn drop(&mut self) {
        let mut taken = self.places.taken();
        if let Some(own) = taken.get_mut(&self.key) {
            *own = own.saturating_sub(1);
            if *own == 0 {
                taken.remove(&self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Places;

    #[test]
    fn a_place_is_free_again() {
        let places = Places::new(2, 3);
        let first = places.enter('a');
        let second = places.enter('a');
        assert!(first.is_some() && second.is_some());
        assert!(places.enter('a').is_none());
        let other = places.enter('b');
        assert!(other.is_some());
        assert!(places.enter('c').is_none());
        drop(first);
        assert!(places.enter('c').is_some());
        drop((second, other));
        assert!(places.taken().is_empty());
    }
}
