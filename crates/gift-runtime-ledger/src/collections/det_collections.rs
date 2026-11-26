// @spec(SPEC-M4)
//! `no_std` / `core_m0` 零堆分配确定性集合与双缓冲 `step()` ABI 支持
//!
//! 特性：
//! - 100% `core` 兼容（无 `alloc`、无 `std`、无 `unsafe`、无 `HashMap` 哈希随机化）
//! - SoA（Structure of Arrays）内存布局，缓存友好且不要求 `K`/`V`/`T: Copy + Default`
//! - 确定性插入序迭代 + 确定性无墓碑开放寻址（均摊 O(1)、最坏固定上界 N 步）
//! - 稀疏原地 `Clone::clone_from` 与 `&State` / `&mut StepScratch` 双缓冲 ABI


#![forbid(unsafe_code)]


use core::fmt;
use core::mem;


/// 索引表空槽标记
const EMPTY_SLOT: u32 = u32::MAX;


/// 固定容量越界错误（`core_m0` 零 panic 契约）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacityError {
    pub capacity: usize,
}


impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bounded collection capacity exceeded (cap={})", self.capacity)
    }
}


/// 确定性无随机化哈希契约（替代 `std::collections::hash_map::RandomState`）
///
/// 采用固定 FNV-1a 64-bit 基址与 SplitMix64 雪崩混合，确保跨平台、跨进程 100% 确定性。
pub trait DetKeyHash {
    fn det_hash(&self) -> u64;
}


#[inline]
const fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    splitmix64(hash)
}


#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}


macro_rules! impl_det_hash_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl DetKeyHash for $ty {
                #[inline]
                fn det_hash(&self) -> u64 {
                    fnv1a_bytes(&self.to_le_bytes())
                }
            }
        )*
    };
}


impl_det_hash_int!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);


impl DetKeyHash for &str {
    #[inline]
    fn det_hash(&self) -> u64 {
        fnv1a_bytes(self.as_bytes())
    }
}


impl<const M: usize> DetKeyHash for [u8; M] {
    #[inline]
    fn det_hash(&self) -> u64 {
        fnv1a_bytes(self)
    }
}


// ============================================================================
// 1. DetIndexMap<K, V, const N: usize> (SoA + 确定性插入序 + 固定步长开放寻址)
// ============================================================================


/// 零堆分配、SoA 布局、确定性插入序的固定容量索引映射表
#[derive(Debug)]
pub struct DetIndexMap<K, V, const N: usize> {
    keys: [Option<K>; N],
    values: [Option<V>; N],
    hashes: [u64; N],
    index_slots: [u32; N],
    len: usize,
}


impl<K, V, const N: usize> Default for DetIndexMap<K, V, N> {
    fn default() -> Self {
        Self::new()
    }
}


impl<K, V, const N: usize> DetIndexMap<K, V, N> {
    /// 编译期/零成本构造空表（不要求 `K`/`V: Copy + Default`）
    #[must_use]
    pub const fn new() -> Self {
        Self {
            keys: [const { None }; N],
            values: [const { None }; N],
            hashes: [0; N],
            index_slots: [EMPTY_SLOT; N],
            len: 0,
        }
    }


    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }


    #[inline]
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }


    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }


    #[inline]
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == N
    }


    /// 稀疏清空（仅触及 `0..self.len` 活跃元素）
    pub fn clear(&mut self) {
        for i in 0..self.len {
            self.keys[i] = None;
            self.values[i] = None;
            self.hashes[i] = 0;
        }
        self.index_slots.fill(EMPTY_SLOT);
        self.len = 0;
    }


    /// 确定性插入序只读迭代器
    #[inline]
    pub fn iter(&self) -> DetIndexMapIter<'_, K, V, N> {
        DetIndexMapIter {
            map: self,
            cursor: 0,
        }
    }


    /// 确定性插入序可变值迭代器
    #[inline]
    pub fn iter_mut(&mut self) -> DetIndexMapIterMut<'_, K, V> {
        let len = self.len;
        DetIndexMapIterMut {
            keys: self.keys[..len].iter(),
            values: self.values[..len].iter_mut(),
        }
    }
}


impl<K: Eq + DetKeyHash, V, const N: usize> DetIndexMap<K, V, N> {
    /// 返回 `(index_slot_pos, dense_entry_idx)`
    fn probe_existing(&self, key: &K, hash: u64) -> Option<(usize, usize)> {
        if N == 0 || self.len == 0 {
            return None;
        }
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            let entry = self.index_slots[slot];
            if entry == EMPTY_SLOT {
                return None;
            }
            let idx = entry as usize;
            if self.hashes[idx] == hash && self.keys[idx].as_ref() == Some(key) {
                return Some((slot, idx));
            }
        }
        None
    }


    /// 均摊 O(1)、最坏固定上界 N 步查找
    #[inline]
    #[must_use]
    pub fn get(&self, key: &K) -> Option<&V> {
        let hash = key.det_hash();
        let (_, idx) = self.probe_existing(key, hash)?;
        self.values[idx].as_ref()
    }


    /// 可变查找
    #[inline]
    #[must_use]
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let hash = key.det_hash();
        let (_, idx) = self.probe_existing(key, hash)?;
        self.values[idx].as_mut()
    }


    #[inline]
    #[must_use]
    pub fn contains_key(&self, key: &K) -> bool {
        let hash = key.det_hash();
        self.probe_existing(key, hash).is_some()
    }


    /// 零 panic 插入或覆盖；容量满时返回 `Err(CapacityError)`
    pub fn try_insert(&mut self, key: K, value: V) -> Result<Option<V>, CapacityError> {
        if N == 0 {
            return Err(CapacityError { capacity: 0 });
        }
        let hash = key.det_hash();
        if let Some((_, idx)) = self.probe_existing(&key, hash) {
            return Ok(self.values[idx].replace(value));
        }
        if self.len >= N {
            return Err(CapacityError { capacity: N });
        }


        let new_idx = self.len;
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            if self.index_slots[slot] == EMPTY_SLOT {
                self.keys[new_idx] = Some(key);
                self.values[new_idx] = Some(value);
                self.hashes[new_idx] = hash;
                self.index_slots[slot] = new_idx as u32;
                self.len += 1;
                return Ok(None);
            }
        }
        Err(CapacityError { capacity: N })
    }


    /// 严格保插入序删除（O(len) 平移 + 重建索引，零墓碑）
    pub fn shift_remove(&mut self, key: &K) -> Option<V> {
        let hash = key.det_hash();
        let (_, pos) = self.probe_existing(key, hash)?;
        let removed_val = self.values[pos].take();
        self.keys[pos] = None;


        for i in pos..(self.len - 1) {
            self.keys[i] = self.keys[i + 1].take();
            self.values[i] = self.values[i + 1].take();
            self.hashes[i] = self.hashes[i + 1];
        }
        self.hashes[self.len - 1] = 0;
        self.len -= 1;
        self.rebuild_index();
        removed_val
    }


    /// O(1) 确定性交换删除（无墓碑后向移位删除，不保持尾部顺序）
    pub fn swap_remove(&mut self, key: &K) -> Option<V> {
        let hash = key.det_hash();
        let (slot, pos) = self.probe_existing(key, hash)?;
        let removed_val = self.values[pos].take();
        self.keys[pos] = None;
        self.remove_index_slot_backward_shift(slot);


        let last = self.len - 1;
        self.len = last;
        if pos < last {
            self.keys[pos] = self.keys[last].take();
            self.values[pos] = self.values[last].take();
            let moved_hash = self.hashes[last];
            self.hashes[pos] = moved_hash;
            self.hashes[last] = 0;
            self.repoint_index_entry(moved_hash, last as u32, pos as u32);
        } else {
            self.hashes[pos] = 0;
        }
        removed_val
    }


    /// 无墓碑后向移位删除（保证探测链连续性，最多 N 步必然终止）
    fn remove_index_slot_backward_shift(&mut self, mut hole: usize) {
        self.index_slots[hole] = EMPTY_SLOT;
        if N <= 1 {
            return;
        }
        let mut curr = (hole + 1) % N;
        loop {
            let entry = self.index_slots[curr];
            if entry == EMPTY_SLOT {
                break;
            }
            let ideal = (self.hashes[entry as usize] as usize) % N;
            let dist_hole = (hole + N - ideal) % N;
            let dist_curr = (curr + N - ideal) % N;
            if dist_hole < dist_curr {
                self.index_slots[hole] = entry;
                self.index_slots[curr] = EMPTY_SLOT;
                hole = curr;
            }
            curr = (curr + 1) % N;
        }
    }


    fn repoint_index_entry(&mut self, hash: u64, old_entry: u32, new_entry: u32) {
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            if self.index_slots[slot] == old_entry {
                self.index_slots[slot] = new_entry;
                return;
            }
            if self.index_slots[slot] == EMPTY_SLOT {
                return;
            }
        }
    }


    fn rebuild_index(&mut self) {
        self.index_slots.fill(EMPTY_SLOT);
        if N == 0 {
            return;
        }
        for idx in 0..self.len {
            let start = (self.hashes[idx] as usize) % N;
            for step in 0..N {
                let slot = (start + step) % N;
                if self.index_slots[slot] == EMPTY_SLOT {
                    self.index_slots[slot] = idx as u32;
                    break;
                }
            }
        }
    }
}


/// 稀疏原地 `clone_from`：避免大数组栈临时变量与 $O(N)$ 死槽克隆
impl<K: Clone, V: Clone, const N: usize> Clone for DetIndexMap<K, V, N> {
    fn clone(&self) -> Self {
        let mut out = Self::new();
        out.clone_from(self);
        out
    }


    fn clone_from(&mut self, source: &Self) {
        let old_len = self.len;
        let new_len = source.len;
        for i in 0..new_len {
            match (&mut self.keys[i], &source.keys[i]) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
            match (&mut self.values[i], &source.values[i]) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
            self.hashes[i] = source.hashes[i];
        }
        for i in new_len..old_len {
            self.keys[i] = None;
            self.values[i] = None;
            self.hashes[i] = 0;
        }
        self.index_slots = source.index_slots;
        self.len = new_len;
    }
}


impl<K: PartialEq, V: PartialEq, const N: usize> PartialEq for DetIndexMap<K, V, N> {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        for i in 0..self.len {
            if self.keys[i] != other.keys[i] || self.values[i] != other.values[i] {
                return false;
            }
        }
        true
    }
}


impl<K: Eq, V: Eq, const N: usize> Eq for DetIndexMap<K, V, N> {}


pub struct DetIndexMapIter<'a, K, V, const N: usize> {
    map: &'a DetIndexMap<K, V, N>,
    cursor: usize,
}


impl<'a, K, V, const N: usize> Iterator for DetIndexMapIter<'a, K, V, N> {
    type Item = (&'a K, &'a V);


    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.map.len {
            return None;
        }
        let idx = self.cursor;
        self.cursor += 1;
        let k = self.map.keys[idx].as_ref()?;
        let v = self.map.values[idx].as_ref()?;
        Some((k, v))
    }


    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.map.len.saturating_sub(self.cursor);
        (rem, Some(rem))
    }
}


impl<K, V, const N: usize> ExactSizeIterator for DetIndexMapIter<'_, K, V, N> {}


pub struct DetIndexMapIterMut<'a, K, V> {
    keys: core::slice::Iter<'a, Option<K>>,
    values: core::slice::IterMut<'a, Option<V>>,
}


impl<'a, K, V> Iterator for DetIndexMapIterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);


    fn next(&mut self) -> Option<Self::Item> {
        let k = self.keys.next()?.as_ref()?;
        let v = self.values.next()?.as_mut()?;
        Some((k, v))
    }
}


// ============================================================================
// 2. BoundedSet<T, const N: usize> (零堆分配 SoA 确定性集合)
// ============================================================================


/// 零堆分配、确定性插入序、固定步长查找的有界集合
#[derive(Debug, PartialEq, Eq)]
pub struct BoundedSet<T, const N: usize> {
    items: [Option<T>; N],
    hashes: [u64; N],
    index_slots: [u32; N],
    len: usize,
}


impl<T, const N: usize> Default for BoundedSet<T, N> {
    fn default() -> Self {
        Self::new()
    }
}


impl<T, const N: usize> BoundedSet<T, N> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: [const { None }; N],
            hashes: [0; N],
            index_slots: [EMPTY_SLOT; N],
            len: 0,
        }
    }


    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }


    #[inline]
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }


    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }


    pub fn clear(&mut self) {
        for i in 0..self.len {
            self.items[i] = None;
            self.hashes[i] = 0;
        }
        self.index_slots.fill(EMPTY_SLOT);
        self.len = 0;
    }


    #[inline]
    pub fn iter(&self) -> BoundedSetIter<'_, T, N> {
        BoundedSetIter {
            set: self,
            cursor: 0,
        }
    }
}


impl<T: Eq + DetKeyHash, const N: usize> BoundedSet<T, N> {
    fn probe_existing(&self, item: &T, hash: u64) -> Option<(usize, usize)> {
        if N == 0 || self.len == 0 {
            return None;
        }
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            let entry = self.index_slots[slot];
            if entry == EMPTY_SLOT {
                return None;
            }
            let idx = entry as usize;
            if self.hashes[idx] == hash && self.items[idx].as_ref() == Some(item) {
                return Some((slot, idx));
            }
        }
        None
    }


    #[inline]
    #[must_use]
    pub fn contains(&self, item: &T) -> bool {
        let hash = item.det_hash();
        self.probe_existing(item, hash).is_some()
    }


    /// 零 panic 插入：返回 `Ok(true)` 表示新插入，`Ok(false)` 表示已存在
    pub fn try_insert(&mut self, item: T) -> Result<bool, CapacityError> {
        if N == 0 {
            return Err(CapacityError { capacity: 0 });
        }
        let hash = item.det_hash();
        if self.probe_existing(&item, hash).is_some() {
            return Ok(false);
        }
        if self.len >= N {
            return Err(CapacityError { capacity: N });
        }


        let new_idx = self.len;
        let start = (hash as usize) % N;
        for step in 0..N {
            let slot = (start + step) % N;
            if self.index_slots[slot] == EMPTY_SLOT {
                self.items[new_idx] = Some(item);
                self.hashes[new_idx] = hash;
                self.index_slots[slot] = new_idx as u32;
                self.len += 1;
                return Ok(true);
            }
        }
        Err(CapacityError { capacity: N })
    }


    /// 保插入序删除
    pub fn shift_remove(&mut self, item: &T) -> bool {
        let hash = item.det_hash();
        let Some((_, pos)) = self.probe_existing(item, hash) else {
            return false;
        };
        self.items[pos] = None;
        for i in pos..(self.len - 1) {
            self.items[i] = self.items[i + 1].take();
            self.hashes[i] = self.hashes[i + 1];
        }
        self.hashes[self.len - 1] = 0;
        self.len -= 1;
        self.rebuild_index();
        true
    }


    fn rebuild_index(&mut self) {
        self.index_slots.fill(EMPTY_SLOT);
        if N == 0 {
            return;
        }
        for idx in 0..self.len {
            let start = (self.hashes[idx] as usize) % N;
            for step in 0..N {
                let slot = (start + step) % N;
                if self.index_slots[slot] == EMPTY_SLOT {
                    self.index_slots[slot] = idx as u32;
                    break;
                }
            }
        }
    }
}


impl<T: Clone, const N: usize> Clone for BoundedSet<T, N> {
    fn clone(&self) -> Self {
        let mut out = Self::new();
        out.clone_from(self);
        out
    }


    fn clone_from(&mut self, source: &Self) {
        let old_len = self.len;
        let new_len = source.len;
        for i in 0..new_len {
            match (&mut self.items[i], &source.items[i]) {
                (Some(dst), Some(src)) => dst.clone_from(src),
                (dst, src) => *dst = src.clone(),
            }
            self.hashes[i] = source.hashes[i];
        }
        for i in new_len..old_len {
            self.items[i] = None;
            self.hashes[i] = 0;
        }
        self.index_slots = source.index_slots;
        self.len = new_len;
    }
}


pub struct BoundedSetIter<'a, T, const N: usize> {
    set: &'a BoundedSet<T, N>,
    cursor: usize,
}


impl<'a, T, const N: usize> Iterator for BoundedSetIter<'a, T, N> {
    type Item = &'a T;


    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.set.len {
            return None;
        }
        let idx = self.cursor;
        self.cursor += 1;
        self.set.items[idx].as_ref()
    }


    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.set.len.saturating_sub(self.cursor);
        (rem, Some(rem))
    }
}


impl<T, const N: usize> ExactSizeIterator for BoundedSetIter<'_, T, N> {}


// ============================================================================
// 3. 双缓冲 `&State` / `&mut StepScratch` ABI 原语（`core_m0` 零 Reject 拷贝）
// ============================================================================


/// 轻量级栈返回状态机决策（<= 32B）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDecision<Err> {
    Commit { outbox_len: usize },
    Park { wait_key: u64, outbox_len: usize },
    Reject { err: Err },
}


/// 写入缓冲区：承载下一帧状态 `next_state` 与固定容量出站事件队列
#[derive(Debug)]
pub struct StepScratch<S, E, const MAX_OUTBOX: usize> {
    pub next_state: S,
    outbox: [Option<E>; MAX_OUTBOX],
    outbox_len: usize,
}


impl<S, E, const MAX_OUTBOX: usize> StepScratch<S, E, MAX_OUTBOX> {
    #[must_use]
    pub const fn new(initial_next_state: S) -> Self {
        Self {
            next_state: initial_next_state,
            outbox: [const { None }; MAX_OUTBOX],
            outbox_len: 0,
        }
    }


    /// 仅在只读预校验通过后调用：执行稀疏原地 `clone_from`，避免 Reject 路径发生任何状态拷贝
    #[inline]
    pub fn sync_from(&mut self, current_state: &S)
    where
        S: Clone,
    {
        self.next_state.clone_from(current_state);
        self.clear_outbox();
    }


    pub fn clear_outbox(&mut self) {
        for i in 0..self.outbox_len {
            self.outbox[i] = None;
        }
        self.outbox_len = 0;
    }


    pub fn try_emit(&mut self, event: E) -> Result<(), CapacityError> {
        if self.outbox_len >= MAX_OUTBOX {
            return Err(CapacityError {
                capacity: MAX_OUTBOX,
            });
        }
        self.outbox[self.outbox_len] = Some(event);
        self.outbox_len += 1;
        Ok(())
    }


    #[inline]
    #[must_use]
    pub const fn outbox_len(&self) -> usize {
        self.outbox_len
    }


    #[inline]
    #[must_use]
    pub fn outbox_get(&self, idx: usize) -> Option<&E> {
        if idx >= self.outbox_len {
            return None;
        }
        self.outbox[idx].as_ref()
    }
}


/// 双缓冲执行器：持有 `current: S` 与 `scratch: StepScratch`，`Commit`/`Park` 时 O(1) 交换，`Reject` 零回滚开销
#[derive(Debug)]
pub struct DoubleBufferedRunner<S, E, const MAX_OUTBOX: usize> {
    current: S,
    scratch: StepScratch<S, E, MAX_OUTBOX>,
}


impl<S, E, const MAX_OUTBOX: usize> DoubleBufferedRunner<S, E, MAX_OUTBOX> {
    #[must_use]
    pub const fn new(initial_current: S, initial_scratch: S) -> Self {
        Self {
            current: initial_current,
            scratch: StepScratch::new(initial_scratch),
        }
    }


    #[inline]
    #[must_use]
    pub const fn state(&self) -> &S {
        &self.current
    }


    #[inline]
    #[must_use]
    pub const fn scratch(&self) -> &StepScratch<S, E, MAX_OUTBOX> {
        &self.scratch
    }


    /// 执行一步状态迁移：只读暴露 `&S`，写入定向至 `&mut StepScratch`
    pub fn execute_step<Ev, Err, F>(&mut self, event: &Ev, step_fn: F) -> StepDecision<Err>
    where
        F: FnOnce(&S, &Ev, &mut StepScratch<S, E, MAX_OUTBOX>) -> StepDecision<Err>,
    {
        let decision = step_fn(&self.current, event, &mut self.scratch);
        match decision {
            StepDecision::Commit { .. } | StepDecision::Park { .. } => {
                mem::swap(&mut self.current, &mut self.scratch.next_state);
            }
            StepDecision::Reject { .. } => {
                // `self.current` 全程不可变，原子回滚零开销
            }
        }
        decision
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn test_det_index_map_insertion_order_and_removals() {
        let mut map: DetIndexMap<u64, i64, 4> = DetIndexMap::new();
        assert_eq!(map.try_insert(30, 300), Ok(None));
        assert_eq!(map.try_insert(10, 100), Ok(None));
        assert_eq!(map.try_insert(20, 200), Ok(None));
        assert_eq!(map.try_insert(40, 400), Ok(None));
        assert_eq!(map.try_insert(50, 500), Err(CapacityError { capacity: 4 }));


        // 严格保持插入顺序：30 -> 10 -> 20 -> 40
        let mut iter = map.iter();
        assert_eq!(iter.next(), Some((&30, &300)));
        assert_eq!(iter.next(), Some((&10, &100)));
        assert_eq!(iter.next(), Some((&20, &200)));
        assert_eq!(iter.next(), Some((&40, &400)));
        assert_eq!(iter.next(), None);


        // 覆盖已有键不改变插入序且不触发容量溢出
        assert_eq!(map.try_insert(10, 101), Ok(Some(100)));
        assert_eq!(map.get(&10), Some(&101));


        // shift_remove 保持剩余键插入顺序
        assert_eq!(map.shift_remove(&10), Some(101));
        let keys_after_shift: [u64; 3] = {
            let mut arr = [0u64; 3];
            for (i, (k, _)) in map.iter().enumerate() {
                arr[i] = *k;
            }
            arr
        };
        assert_eq!(keys_after_shift, [30, 20, 40]);


        // swap_remove 保持无墓碑探测正确性
        assert_eq!(map.swap_remove(&30), Some(300));
        assert_eq!(map.get(&30), None);
        assert_eq!(map.get(&20), Some(&200));
        assert_eq!(map.get(&40), Some(&400));
        assert_eq!(map.len(), 2);
    }


    #[test]
    fn test_bounded_set_deterministic_and_sparse_clone_from() {
        let mut src: BoundedSet<u32, 8> = BoundedSet::new();
        assert_eq!(src.try_insert(9), Ok(true));
        assert_eq!(src.try_insert(3), Ok(true));
        assert_eq!(src.try_insert(9), Ok(false));
        assert_eq!(src.try_insert(7), Ok(true));


        let mut dst: BoundedSet<u32, 8> = BoundedSet::new();
        for x in 100..106 {
            assert_eq!(dst.try_insert(x), Ok(true));
        }
        assert_eq!(dst.len(), 6);


        // 稀疏 clone_from：仅复制 3 个活跃槽并清理 3..6 旧槽
        dst.clone_from(&src);
        assert_eq!(dst.len(), 3);
        assert!(dst.contains(&9));
        assert!(dst.contains(&3));
        assert!(dst.contains(&7));
        assert!(!dst.contains(&100));


        let mut it = dst.iter();
        assert_eq!(it.next(), Some(&9));
        assert_eq!(it.next(), Some(&3));
        assert_eq!(it.next(), Some(&7));
        assert_eq!(it.next(), None);
    }


    #[test]
    fn test_double_buffered_step_abi_zero_copy_on_reject() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct LedgerState {
            balances: DetIndexMap<u64, u64, 8>,
            seen_nonces: BoundedSet<u64, 8>,
        }


        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum LedgerErr {
            DuplicateNonce,
            InsufficientFunds,
            CapacityFull,
        }


        struct Transfer {
            from: u64,
            to: u64,
            amount: u64,
            nonce: u64,
        }


        fn make_init() -> LedgerState {
            let mut balances = DetIndexMap::new();
            let _ = balances.try_insert(1, 500);
            let _ = balances.try_insert(2, 100);
            LedgerState {
                balances,
                seen_nonces: BoundedSet::new(),
            }
        }


        let mut runner: DoubleBufferedRunner<LedgerState, u64, 4> =
            DoubleBufferedRunner::new(make_init(), make_init());


        let step_fn = |state: &LedgerState,
                       ev: &Transfer,
                       scratch: &mut StepScratch<LedgerState, u64, 4>|
         -> StepDecision<LedgerErr> {
            // Stage 1-5：只读校验（Reject 路径 0 字节状态拷贝）
            if state.seen_nonces.contains(&ev.nonce) {
                return StepDecision::Reject {
                    err: LedgerErr::DuplicateNonce,
                };
            }
            let from_bal = state.balances.get(&ev.from).copied().unwrap_or(0);
            if from_bal < ev.amount {
                return StepDecision::Reject {
                    err: LedgerErr::InsufficientFunds,
                };
            }


            // Stage 6：稀疏同步后直接修改 `scratch.next_state`
            scratch.sync_from(state);
            let to_bal = scratch.next_state.balances.get(&ev.to).copied().unwrap_or(0);
            if scratch
                .next_state
                .balances
                .try_insert(ev.from, from_bal - ev.amount)
                .is_err()
                || scratch
                    .next_state
                    .balances
                    .try_insert(ev.to, to_bal + ev.amount)
                    .is_err()
                || scratch.next_state.seen_nonces.try_insert(ev.nonce).is_err()
                || scratch.try_emit(ev.nonce).is_err()
            {
                return StepDecision::Reject {
                    err: LedgerErr::CapacityFull,
                };
            }


            StepDecision::Commit {
                outbox_len: scratch.outbox_len(),
            }
        };


        // 1. 余额不足 -> Reject（零拷贝，状态不变）
        let d1 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 999,
                nonce: 1,
            },
            step_fn,
        );
        assert_eq!(
            d1,
            StepDecision::Reject {
                err: LedgerErr::InsufficientFunds
            }
        );
        assert_eq!(runner.state().balances.get(&1), Some(&500));


        // 2. 合法转账 -> Commit + O(1) 双缓冲交换
        let d2 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 200,
                nonce: 42,
            },
            step_fn,
        );
        assert_eq!(d2, StepDecision::Commit { outbox_len: 1 });
        assert_eq!(runner.state().balances.get(&1), Some(&300));
        assert_eq!(runner.state().balances.get(&2), Some(&300));
        assert_eq!(runner.scratch().outbox_get(0), Some(&42));


        // 3. 重复 nonce -> Reject
        let d3 = runner.execute_step(
            &Transfer {
                from: 1,
                to: 2,
                amount: 50,
                nonce: 42,
            },
            step_fn,
        );
        assert_eq!(
            d3,
            StepDecision::Reject {
                err: LedgerErr::DuplicateNonce
            }
        );
        assert_eq!(runner.state().balances.get(&1), Some(&300));
    }
}