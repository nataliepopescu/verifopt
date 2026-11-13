//! Port of samples/lib/hashmap.mor (Morphic, da679c4).
//!
//! A map with separate chaining; its hash and equality functions are
//! function values ([`Fun`]) stored in the map.

use crate::core::{array, iter, option, string};
use crate::{Fun, fun};

pub mod bucket {
    //! Port of `hashmap.mor`'s `module Bucket`.

    use crate::core::{array, iter};
    use crate::{Fun, fun};

    #[derive(Clone)]
    pub struct Entry<K, V>(pub K, pub V);

    #[derive(Clone)]
    pub struct Bucket<K, V>(pub Vec<Entry<K, V>>);

    pub fn empty<K, V>() -> Bucket<K, V> {
        Bucket(Vec::new())
    }

    pub fn find<K: Clone + 'static, V: Clone + 'static>(this: &Bucket<K, V>, key: K, eq: Fun<(K, K), bool>) -> Option<V> {
        let Bucket(entries) = this;
        iter::find_map(
            iter::items(entries.clone()),
            fun(move |Entry(k, v): Entry<K, V>| if eq((k, key.clone())) { Some(v) } else { None }),
        )
    }

    pub fn insert<K: Clone + 'static, V: Clone>(this: Bucket<K, V>, key: K, value: V, eq: Fun<(K, K), bool>) -> Bucket<K, V> {
        let Bucket(entries) = this;
        let key2 = key.clone();
        match array::find_index(&entries, fun(move |Entry(k, _): Entry<K, V>| eq((k, key2.clone())))) {
            Some(idx) => Bucket(array::set(entries, idx, Entry(key, value))),
            None => Bucket(array::push(entries, Entry(key, value))),
        }
    }

    pub fn remove<K: Clone + 'static, V: Clone + 'static>(this: Bucket<K, V>, key: K, eq: Fun<(K, K), bool>) -> Bucket<K, V> {
        let Bucket(entries) = this;
        Bucket(array::from_iter(iter::filter(
            iter::items(entries),
            fun(move |Entry(k, _): Entry<K, V>| !eq((k, key.clone()))),
        )))
    }
}

use bucket::{Bucket, Entry};

/// `HashMap(number of buckets, hash function, equality function, buckets,
/// total number of entries)`.
pub struct HashMap<K, V>(i64, Fun<K, i64>, Fun<(K, K), bool>, Vec<Bucket<K, V>>, i64);

impl<K: Clone, V: Clone> Clone for HashMap<K, V> {
    fn clone(&self) -> Self {
        HashMap(self.0, self.1.clone(), self.2.clone(), self.3.clone(), self.4)
    }
}

pub fn empty<K: 'static, V: 'static>(hash: Fun<K, i64>, eq: Fun<(K, K), bool>) -> HashMap<K, V> {
    HashMap(8, hash, eq, array::fill_with(8, fun(|()| bucket::empty())), 0)
}

fn i64_mod(x: i64, y: i64) -> i64 {
    x.wrapping_sub((x / y).wrapping_mul(y))
}

fn get_bucket_index(hash: i64, size: i64) -> i64 {
    i64_mod(
        // Ensure positive
        if hash < 0 { hash.wrapping_neg() } else { hash },
        size,
    )
}

pub fn get<K: Clone + 'static, V: Clone + 'static>(this: &HashMap<K, V>, key: K) -> Option<V> {
    let HashMap(size, hash, eq, buckets, _) = this;
    let bucket_idx = get_bucket_index(hash(key.clone()), *size);
    match array::try_get(buckets, bucket_idx) {
        Some(bucket) => bucket::find(&bucket, key, eq.clone()),
        None => None,
    }
}

fn resize_if_needed<K: Clone + 'static, V: Clone + 'static>(map: HashMap<K, V>) -> HashMap<K, V> {
    let HashMap(size, hash, eq, buckets, count) = map;
    // Resize when load factor > 0.75
    if count > (size * 3 / 4) {
        let new_size = size * 2;
        let new_buckets = array::fill_with(new_size, fun(|()| bucket::empty()));
        // Rehash all entries
        let new_map = HashMap(new_size, hash, eq, new_buckets, 0);
        iter::foldl(
            iter::items(buckets),
            new_map,
            fun(|(acc, Bucket(entries)): (HashMap<K, V>, Bucket<K, V>)| {
                iter::foldl(
                    iter::items(entries),
                    acc,
                    fun(|(m, Entry(k, v)): (HashMap<K, V>, Entry<K, V>)| insert_internal(m, k, v)),
                )
            }),
        )
    } else {
        HashMap(size, hash, eq, buckets, count)
    }
}

fn insert_internal<K: Clone + 'static, V: Clone + 'static>(this: HashMap<K, V>, key: K, value: V) -> HashMap<K, V> {
    let HashMap(size, hash, eq, buckets, count) = this;
    let bucket_idx = get_bucket_index(hash(key.clone()), size);
    let old_bucket = array::get(&buckets, bucket_idx);
    let had_key = option::is_some(&bucket::find(&old_bucket, key.clone(), eq.clone()));
    let eq2 = eq.clone();
    let new_buckets = array::update(
        buckets,
        bucket_idx,
        fun(move |bucket| bucket::insert(bucket, key.clone(), value.clone(), eq2.clone())),
    );
    HashMap(size, hash, eq, new_buckets, if had_key { count } else { count + 1 })
}

pub fn insert<K: Clone + 'static, V: Clone + 'static>(this: HashMap<K, V>, key: K, value: V) -> HashMap<K, V> {
    resize_if_needed(insert_internal(this, key, value))
}

pub fn remove<K: Clone + 'static, V: Clone + 'static>(this: HashMap<K, V>, key: K) -> HashMap<K, V> {
    let HashMap(size, hash, eq, buckets, count) = this;
    let bucket_idx = get_bucket_index(hash(key.clone()), size);
    let old_bucket = array::get(&buckets, bucket_idx);
    let had_key = option::is_some(&bucket::find(&old_bucket, key.clone(), eq.clone()));
    let eq2 = eq.clone();
    let new_buckets =
        array::update(buckets, bucket_idx, fun(move |bucket| bucket::remove(bucket, key.clone(), eq2.clone())));
    HashMap(size, hash, eq, new_buckets, if had_key { count - 1 } else { count })
}

pub fn is_empty<K, V>(this: &HashMap<K, V>) -> bool {
    let HashMap(_, _, _, _, count) = this;
    *count == 0
}

// Utility functions for common key types

pub fn string_hash(s: &[u8]) -> i64 {
    // Simple string hash function
    iter::foldl(iter::items(s.to_vec()), 0, fun(|(acc, u8): (i64, u8)| acc.wrapping_mul(31).wrapping_add(u8 as i64)))
}

pub fn string_eq(a: &[u8], b: &[u8]) -> bool {
    array::equal(a, b, fun(|(p, q): (u8, u8)| p == q))
}

/// Create a HashMap specialized for string keys (a constant in Morphic).
pub fn string_hashmap<V: 'static>() -> HashMap<Vec<u8>, V> {
    empty(fun(|s: Vec<u8>| string_hash(&s)), fun(|(a, b): (Vec<u8>, Vec<u8>)| string_eq(&a, &b)))
}

pub fn to_string<K: Clone + 'static, V: Clone + 'static>(
    this: &HashMap<K, V>,
    key_to_str: Fun<K, Vec<u8>>,
    val_to_str: Fun<V, Vec<u8>>,
) -> Vec<u8> {
    let HashMap(_, _, _, buckets, _) = this;
    let entries = array::from_iter(iter::map(
        iter::flat_map(iter::items(buckets.clone()), fun(|Bucket(entries): Bucket<K, V>| iter::items(entries))),
        fun(move |Entry(k, v): Entry<K, V>| string::join(&[key_to_str(k), b" -> ".to_vec(), val_to_str(v)], b"")),
    ));
    string::concat(string::concat(b"HashMap{".to_vec(), &string::join(&entries, b", ")), b"}")
}
