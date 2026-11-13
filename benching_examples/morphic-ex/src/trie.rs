//! Port of samples/lib/trie.mor (Morphic, da679c4).
//!
//! The nested modules `SparseArray` and `Node` are [`sparse_array`] and
//! [`node`]. A node's children are `Rc<Node v>` (the recursive field), so
//! reading a child shares it as Morphic does; an update unwraps the `Rc`
//! (refcount 1 when the trie is updated in place, as Morphic's would be).

use crate::core::func::constant;
use crate::core::iter::{self, Iter};
use crate::{Fun, fun};

pub mod sparse_array {
    use std::cell::RefCell;

    use crate::core::{array, option};
    use crate::{Fun, fun};

    /// `SparseArray(size when nonempty, Option (backing array, number of
    /// populated entries))`; the store is `None` when no entry is populated.
    pub struct SparseArray<A>(pub Fun<(), i64>, pub Option<(Vec<Option<A>>, i64)>);

    impl<A: Clone> Clone for SparseArray<A> {
        fn clone(&self) -> Self {
            SparseArray(self.0.clone(), self.1.clone())
        }
    }

    /// Morphic's builtin `extract(arr, i)`: the element and a function putting
    /// a value back into its slot. Morphic's replacement function is used
    /// once (the array is consumed); calling this one twice panics.
    fn extract<A: 'static>(mut arr: Vec<Option<A>>, i: i64) -> (Option<A>, Fun<Option<A>, Vec<Option<A>>>) {
        let val = arr[i as usize].take();
        let hole = RefCell::new(Some(arr));
        let replace = fun(move |new_val: Option<A>| {
            let mut arr = hole.borrow_mut().take().expect("extract: array already replaced");
            arr[i as usize] = new_val;
            arr
        });
        (val, replace)
    }

    pub fn lazy_size<A>(this: &SparseArray<A>) -> Fun<(), i64> {
        let SparseArray(size, _) = this;
        size.clone()
    }

    pub fn empty<A>(size: Fun<(), i64>) -> SparseArray<A> {
        SparseArray(size, None)
    }

    pub fn is_empty<A>(this: &SparseArray<A>) -> bool {
        let SparseArray(_, store) = this;
        option::is_none(store)
    }

    pub fn get<A: Clone>(this: &SparseArray<A>, i: i64) -> Option<A> {
        match this {
            SparseArray(_, Some((arr, _))) => array::get(arr, i),
            SparseArray(size, None) => {
                if i < size(()) {
                    None
                } else {
                    panic!("Sparse array index out of bounds")
                }
            }
        }
    }

    pub fn sparse_array_extract<A: 'static>(
        this: SparseArray<A>,
        i: i64,
    ) -> (Option<A>, Fun<Option<A>, SparseArray<A>>) {
        match this {
            SparseArray(size, Some((arr, num_pop))) => {
                let (val, replace_arr) = extract(arr, i);
                let num_pop_without_val = if option::is_some(&val) { num_pop.wrapping_sub(1) } else { num_pop };
                let replace_this = fun(move |new_val: Option<A>| {
                    if option::is_some(&new_val) {
                        SparseArray(size.clone(), Some((replace_arr(new_val), num_pop_without_val.wrapping_add(1))))
                    } else if num_pop_without_val > 0 {
                        SparseArray(size.clone(), Some((replace_arr(None), num_pop_without_val)))
                    } else {
                        SparseArray(size.clone(), None)
                    }
                });
                (val, replace_this)
            }
            SparseArray(size, None) => {
                if i < size(()) {
                    let replace_this = fun(move |new_opt_val: Option<A>| {
                        if option::is_some(&new_opt_val) {
                            let init_arr = array::fill_with(size(()), fun(|()| None));
                            SparseArray(size.clone(), Some((array::set(init_arr, i, new_opt_val), 1)))
                        } else {
                            SparseArray(size.clone(), None)
                        }
                    });
                    (None, replace_this)
                } else {
                    panic!("Sparse array index out of bounds")
                }
            }
        }
    }

    pub fn update<A: 'static>(this: SparseArray<A>, i: i64, f: Fun<Option<A>, Option<A>>) -> SparseArray<A> {
        let (val, replace) = sparse_array_extract(this, i);
        replace(f(val))
    }
}

pub mod node {
    use std::rc::Rc;

    use super::sparse_array::{self, SparseArray};
    use crate::core::func::constant;
    use crate::core::iter::{self, Iter};
    use crate::core::option;
    use crate::{Fun, fun};

    /// `Node(Option v, SparseArray (Node v))`, children behind `Rc`.
    pub struct Node<V>(pub Option<V>, pub SparseArray<Rc<Node<V>>>);

    impl<V: Clone> Clone for Node<V> {
        fn clone(&self) -> Self {
            Node(self.0.clone(), self.1.clone())
        }
    }

    pub fn empty<V>(size: Fun<(), i64>) -> Node<V> {
        Node(None, sparse_array::empty(size))
    }

    pub fn is_empty<V>(this: &Node<V>) -> bool {
        let Node(leaf, children) = this;
        option::is_none(leaf) && sparse_array::is_empty(children)
    }

    pub fn get<V: Clone + 'static>(this: &Node<V>, key: Iter<i64>) -> Option<V> {
        match iter::next(&key) {
            Some((first, rest)) => {
                let Node(_, children) = this;
                option::and_then(
                    sparse_array::get(children, first),
                    fun(move |child: Rc<Node<V>>| get(&child, rest.clone())),
                )
            }
            None => {
                let Node(leaf, _) = this;
                leaf.clone()
            }
        }
    }

    pub fn update<V: Clone + 'static>(this: Node<V>, key: Iter<i64>, f: Fun<Option<V>, Option<V>>) -> Node<V> {
        match iter::next(&key) {
            Some((first, rest)) => {
                let Node(leaf, children) = this;
                let lazy_size = sparse_array::lazy_size(&children);
                let new_children = sparse_array::update(
                    children,
                    first,
                    fun(move |opt_child: Option<Rc<Node<V>>>| {
                        let new_child = match opt_child {
                            Some(child) => update(Rc::unwrap_or_clone(child), rest.clone(), f.clone()),
                            // See trie.mor: computing `f(None)` here avoids
                            // building a chain of nodes when `f(None) = None`.
                            None => match f(None) {
                                Some(new_val) => update(empty(lazy_size.clone()), rest.clone(), constant(Some(new_val))),
                                None => empty(lazy_size.clone()),
                            },
                        };
                        if is_empty(&new_child) { None } else { Some(Rc::new(new_child)) }
                    }),
                );
                Node(leaf, new_children)
            }
            None => {
                let Node(leaf, children) = this;
                Node(f(leaf), children)
            }
        }
    }
}

use node::Node;

/// `Trie(key components, root)`.
pub struct Trie<K, V>(pub Fun<K, Iter<i64>>, pub Node<V>);

impl<K, V: Clone> Clone for Trie<K, V> {
    fn clone(&self) -> Self {
        Trie(self.0.clone(), self.1.clone())
    }
}

pub fn empty<K, V>(alph_size: Fun<(), i64>, components: Fun<K, Iter<i64>>) -> Trie<K, V> {
    Trie(components, node::empty(alph_size))
}

pub fn is_empty<K, V>(this: &Trie<K, V>) -> bool {
    let Trie(_, root) = this;
    node::is_empty(root)
}

pub fn get<K, V: Clone + 'static>(this: &Trie<K, V>, key: K) -> Option<V> {
    let Trie(components, root) = this;
    node::get(root, components(key))
}

pub fn update<K, V: Clone + 'static>(this: Trie<K, V>, key: K, f: Fun<Option<V>, Option<V>>) -> Trie<K, V> {
    let Trie(components, root) = this;
    let new_root = node::update(root, components(key), f);
    Trie(components, new_root)
}

pub fn set<K, V: Clone + 'static>(this: Trie<K, V>, key: K, opt_val: Option<V>) -> Trie<K, V> {
    let Trie(components, root) = this;
    let new_root = node::update(root, components(key), constant(opt_val));
    Trie(components, new_root)
}

// Concrete tries

/// Morphic's builtin `u8_to_i64`.
fn u8_to_i64(x: u8) -> i64 {
    x as i64
}

/// `bytes_trie` (a top-level value in Morphic; a function here, since it is
/// generic in `v`).
pub fn bytes_trie<V>() -> Trie<Vec<u8>, V> {
    empty(fun(|()| 256), fun(|bytes: Vec<u8>| iter::map(iter::items(bytes), fun(u8_to_i64))))
}

fn nybbles(bytes: Vec<u8>) -> Iter<i64> {
    iter::flat_map(
        iter::items(bytes),
        fun(|u8: u8| {
            iter::cons_lazy(
                fun(move |()| u8_to_i64(u8) & 15),
                fun(move |()| iter::cons_lazy(fun(move |()| u8_to_i64(u8) >> 4), fun(|()| iter::empty()))),
            )
        }),
    )
}

/// `nybbles_trie` (a value in Morphic; a function here, see [`bytes_trie`]).
pub fn nybbles_trie<V>() -> Trie<Vec<u8>, V> {
    empty(fun(|()| 16), fun(nybbles))
}
