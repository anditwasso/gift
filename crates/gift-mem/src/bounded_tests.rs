// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mem::bounded`.

use super::*;
use core::cell::Cell;

fn collect_arr<T: Copy + Default, const N: usize>(iter: impl Iterator<Item = T>) -> [T; N] {
    let mut out = [T::default(); N];
    for (i, x) in iter.enumerate() {
        out[i] = x;
    }
    out
}

#[test]
fn bounded_vec_capacity_insert_remove_and_order() {
    let mut v: BoundedVec<u32, 3> = BoundedVec::new();
    assert!(v.is_empty());
    assert_eq!((v.capacity(), v.remaining()), (3, 3));
    assert_eq!(
        (v.push(10), v.push(30), v.insert(1, 20)),
        (Ok(()), Ok(()), Ok(()))
    );
    assert!(v.is_full());
    assert_eq!(v.push(40), Err(CapacityError::new(3, 3)));
    assert_eq!(v.insert(0, 5), Err(CapacityError::new(3, 3)));
    assert_eq!(
        [
            *v.get(0).expect("idx 0"),
            *v.get(1).expect("idx 1"),
            *v.get(2).expect("idx 2")
        ],
        [10, 20, 30]
    );
    assert_eq!(v.get(3), None);
    assert_eq!((v.remove(1), v.len(), v.remove(99)), (Some(20), 2, None));
    assert_eq!((v.pop(), v.pop(), v.pop()), (Some(30), Some(10), None));
}

#[test]
fn bounded_map_deterministic_sorted_iteration_and_bounds() {
    let mut a: BoundedMap<&str, i32, 4> = BoundedMap::new();
    let mut b: BoundedMap<&str, i32, 4> = BoundedMap::new();
    for (k, v) in [("delta", 4), ("alpha", 1), ("gamma", 3), ("beta", 2)] {
        assert_eq!(a.insert(k, v), Ok(None));
    }
    for (k, v) in [("beta", 2), ("gamma", 3), ("alpha", 1), ("delta", 4)] {
        assert_eq!(b.insert(k, v), Ok(None));
    }
    let a_keys: [&str; 4] = collect_arr(a.keys().copied());
    let b_keys: [&str; 4] = collect_arr(b.keys().copied());
    assert_eq!(a_keys, ["alpha", "beta", "delta", "gamma"]);
    assert_eq!(a_keys, b_keys);
    assert_eq!(a, b);
    assert_eq!(a.insert("epsilon", 5), Err(CapacityError::new(4, 4)));
    assert_eq!(a.insert("beta", 20), Ok(Some(2)));
    assert_eq!(a.get("beta"), Some(&20));
    assert_eq!(a.remove("gamma"), Some(3));
    assert!(!a.contains_key("gamma"));
    assert_eq!(a.insert("epsilon", 5), Ok(None));
    assert_eq!(a.get("epsilon"), Some(&5));
}

#[test]
fn bounded_set_deterministic_order_and_capacity() {
    let mut set: BoundedSet<u16, 3> = BoundedSet::new();
    for x in [30, 10, 20] {
        assert_eq!(set.insert(x), Ok(true));
    }
    assert_eq!(set.insert(20), Ok(false));
    assert_eq!(set.insert(40), Err(CapacityError::new(3, 3)));
    assert_eq!(collect_arr::<u16, 3>(set.iter().copied()), [10, 20, 30]);
    assert!(set.contains(&20));
    assert_eq!(set.take(&20), Some(20));
    assert!(!set.contains(&20));
    assert_eq!(set.insert(5), Ok(true));
    assert_eq!(collect_arr::<u16, 3>(set.iter().copied()), [5, 10, 30]);
}

#[test]
fn zero_capacity_never_panics_and_stack_only_drops_cleanly() {
    let mut empty_vec: BoundedVec<u8, 0> = BoundedVec::new();
    assert!(empty_vec.is_full());
    assert_eq!(empty_vec.push(1), Err(CapacityError::new(0, 0)));
    assert_eq!(empty_vec.pop(), None);

    struct Tracked<'a>(&'a Cell<usize>);
    impl Drop for Tracked<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let drops = Cell::new(0usize);
    {
        let mut v: BoundedVec<Tracked<'_>, 4> = BoundedVec::new();
        for _ in 0..3 {
            v.push(Tracked(&drops)).expect("push");
        }
        assert_eq!(drops.get(), 0);
        let _ = v.remove(1);
        assert_eq!(drops.get(), 1);
        v.clear();
        assert_eq!(drops.get(), 3);
    }
    assert_eq!(drops.get(), 3);
    assert_eq!(
        core::mem::size_of::<BoundedVec<u64, 4>>(),
        core::mem::size_of::<[Option<u64>; 4]>() + core::mem::size_of::<usize>()
    );
}
