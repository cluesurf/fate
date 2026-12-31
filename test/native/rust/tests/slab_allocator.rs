// Live #[global_allocator] stress, alignment, cross-thread, realloc, orphan
// teardown, and per-thread counter verification suite for Fate's emitted 16 KiB
// 15-size-class slab allocator (`deck/compiler/code/compile/rust/emit-allocator.fate`).
//
// The block between `BEGIN FATE SLAB ALLOCATOR` and `END FATE SLAB ALLOCATOR` is
// verified byte-for-byte against `emit-rust-slab-allocator-runtime()` by
// `test/compiler/rust-slab-allocator.fate`.

// === BEGIN FATE SLAB ALLOCATOR ===
// Thread-safe 16 KiB 15-class slab GlobalAlloc with TLS counters.
#[allow(dead_code)]
pub const FATE_SLAB_ENABLED: bool = true;
#[allow(dead_code)]
pub const FATE_SLAB_SIZE: usize = 16384;
#[allow(dead_code)]
pub const FATE_SLAB_HEADER_BYTES: usize = 64;
#[allow(dead_code)]
pub const FATE_SLAB_MAX_ALLOC_SIZE: usize = 2048;
#[allow(dead_code)]
pub const FATE_SLAB_CLASS_COUNT: usize = 15;
#[allow(dead_code)]
pub const FATE_SLAB_SHARD_COUNT: usize = 64;
#[allow(dead_code)]
pub const FATE_SLAB_CLASS_SIZES: [usize; 15] = [
  16,
  32,
  48,
  64,
  80,
  96,
  112,
  128,
  160,
  192,
  256,
  384,
  512,
  1024,
  2048,
];
#[allow(dead_code)]
pub const FATE_SLAB_CLASS_ALIGNS: [usize; 15] = [
  16,
  32,
  16,
  64,
  16,
  32,
  16,
  128,
  32,
  64,
  256,
  128,
  512,
  1024,
  2048,
];
#[allow(dead_code)]
pub const FATE_SLAB_CLASS_DATA_OFFSETS: [usize; 15] = [
  64,
  64,
  64,
  64,
  64,
  64,
  64,
  128,
  64,
  64,
  256,
  128,
  512,
  1024,
  2048,
];
#[allow(dead_code)]
pub const FATE_SLAB_CLASS_CAPACITIES: [usize; 15] = [
  1020,
  510,
  340,
  255,
  204,
  170,
  145,
  127,
  102,
  85,
  63,
  42,
  31,
  15,
  7,
];

#[allow(dead_code)]
pub struct FateSlabAllocator;

// Disable slab caching before the first slab allocation occurs.
// Returns true when disabled, false once slab allocations are live.
#[allow(dead_code)]
#[inline]
pub fn fate_slab_disable_cache() -> bool {
  __fate_slab_internal::disable_cache()
}

#[allow(dead_code)]
#[inline]
pub fn fate_slab_is_active() -> bool {
  __fate_slab_internal::query_slab_active()
}

#[allow(dead_code)]
#[inline]
pub fn fate_heap_allocations() -> u64 {
  __fate_slab_internal::heap_allocations()
}

#[allow(dead_code)]
#[inline]
pub fn fate_heap_bytes() -> u64 {
  __fate_slab_internal::heap_bytes()
}

#[allow(dead_code)]
#[inline]
pub fn fate_slab_hits() -> u64 {
  __fate_slab_internal::slab_hits()
}

#[allow(dead_code)]
#[inline]
pub fn fate_slab_stats() -> (u64, u64, u64) {
  (
    __fate_slab_internal::heap_allocations(),
    __fate_slab_internal::heap_bytes(),
    __fate_slab_internal::slab_hits(),
  )
}

#[allow(dead_code)]
#[inline]
pub fn fate_reset_thread_heap_counters() {
  __fate_slab_internal::reset_thread_counters();
}

#[allow(dead_code, unused_unsafe)]
mod __fate_slab_internal {
  use std::alloc::{GlobalAlloc, Layout, System};
  use std::cell::{Cell, UnsafeCell};
  use std::ptr::null_mut;
  use std::sync::atomic::{
    AtomicBool, AtomicU8, AtomicUsize, Ordering,
  };

  const SLAB_SIZE: usize = super::FATE_SLAB_SIZE;
  const SLAB_OFFSET_MASK: usize = SLAB_SIZE - 1;
  const SLAB_HEADER_BYTES: usize = super::FATE_SLAB_HEADER_BYTES;
  const MAX_SLAB_SIZE: usize = super::FATE_SLAB_MAX_ALLOC_SIZE;
  const NUM_CLASSES: usize = super::FATE_SLAB_CLASS_COUNT;
  const NUM_SHARDS: usize = super::FATE_SLAB_SHARD_COUNT;
  const MAX_CACHED_EMPTY_PER_CLASS: usize = 2;
  const SLAB_MAGIC: u64 = 0x4641_5445_534C_4142;

  const STATE_PARTIAL: u8 = 0;
  const STATE_FULL: u8 = 1;
  const STATE_EMPTY: u8 = 2;

  // 0 = uninitialized, 1 = active, 2 = disabled (System passthrough).
  static SLAB_MODE: AtomicU8 = AtomicU8::new(0);
  static NEXT_SHARD: AtomicUsize = AtomicUsize::new(0);

  struct ThreadLocalState {
    shard: Cell<usize>,
    heap_allocations: Cell<u64>,
    heap_bytes: Cell<u64>,
    slab_hits: Cell<u64>,
  }

  impl ThreadLocalState {
    const fn new() -> Self {
      Self {
        shard: Cell::new(usize::MAX),
        heap_allocations: Cell::new(0),
        heap_bytes: Cell::new(0),
        slab_hits: Cell::new(0),
      }
    }
  }

  // Const-initialized TLS with no Drop: zero heap alloc, teardown-safe.
  thread_local! {
    static THREAD_STATE: ThreadLocalState =
      const { ThreadLocalState::new() };
  }

  #[repr(C, align(64))]
  struct SlabHeader {
    magic: u64,
    free_head: *mut u8,
    prev: *mut SlabHeader,
    next: *mut SlabHeader,
    class_index: u16,
    owner_shard: u16,
    slot_size: u16,
    capacity: u16,
    live_count: u16,
    bump_offset: u16,
    bump_limit: u16,
    list_state: u8,
    _reserved: u8,
  }

  const _: [(); SLAB_HEADER_BYTES] = [(); std::mem::size_of::<SlabHeader>()];
  const _: [(); SLAB_HEADER_BYTES] = [(); std::mem::align_of::<SlabHeader>()];

  #[repr(C)]
  struct ClassBin {
    partial_head: *mut SlabHeader,
    empty_head: *mut SlabHeader,
    empty_count: usize,
  }

  impl ClassBin {
    const fn empty() -> Self {
      Self {
        partial_head: null_mut(),
        empty_head: null_mut(),
        empty_count: 0,
      }
    }
  }

  #[repr(align(128))]
  struct Shard {
    lock: AtomicBool,
    bins: UnsafeCell<[ClassBin; NUM_CLASSES]>,
  }

  // SAFETY: All reads and writes to Shard::bins occur only while
  // holding Shard::lock with Acquire/Release synchronization.
  unsafe impl Sync for Shard {}

  impl Shard {
    const fn new() -> Self {
      Self {
        lock: AtomicBool::new(false),
        bins: UnsafeCell::new([const { ClassBin::empty() }; NUM_CLASSES]),
      }
    }

    #[inline(always)]
    fn acquire(&self) {
      let ok = self.lock.compare_exchange_weak(
        false,
        true,
        Ordering::Acquire,
        Ordering::Relaxed,
      );
      if ok.is_ok() {
        return;
      }
      self.acquire_contended();
    }

    #[cold]
    fn acquire_contended(&self) {
      let mut spins: u32 = 0;
      loop {
        while self.lock.load(Ordering::Relaxed) {
          spins = spins.wrapping_add(1);
          if (spins & 63) == 0 {
            std::thread::yield_now();
          } else {
            std::hint::spin_loop();
          }
        }
        let ok = self.lock.compare_exchange_weak(
          false,
          true,
          Ordering::Acquire,
          Ordering::Relaxed,
        );
        if ok.is_ok() {
          return;
        }
      }
    }

    #[inline(always)]
    fn release(&self) {
      self.lock.store(false, Ordering::Release);
    }
  }

  static SHARDS: [Shard; NUM_SHARDS] = [const { Shard::new() }; NUM_SHARDS];

  #[inline(always)]
  fn slab_is_active_or_lock() -> bool {
    let mode = SLAB_MODE.load(Ordering::Acquire);
    if mode == 1 {
      return true;
    }
    if mode == 2 {
      return false;
    }
    let target = if super::FATE_SLAB_ENABLED { 1 } else { 2 };
    match SLAB_MODE.compare_exchange(
      0,
      target,
      Ordering::AcqRel,
      Ordering::Acquire,
    ) {
      Ok(_) => target == 1,
      Err(actual) => actual == 1,
    }
  }

  #[inline]
  pub fn query_slab_active() -> bool {
    match SLAB_MODE.load(Ordering::Acquire) {
      1 => true,
      2 => false,
      _ => super::FATE_SLAB_ENABLED,
    }
  }

  #[inline]
  pub fn disable_cache() -> bool {
    match SLAB_MODE.compare_exchange(
      0,
      2,
      Ordering::AcqRel,
      Ordering::Acquire,
    ) {
      Ok(_) => true,
      Err(actual) => actual == 2,
    }
  }

  #[inline(always)]
  fn current_shard_index() -> usize {
    match THREAD_STATE.try_with(|state| {
      let cached = state.shard.get();
      if cached < NUM_SHARDS {
        cached
      } else {
        let next = NEXT_SHARD.fetch_add(1, Ordering::Relaxed);
        let assigned = next & (NUM_SHARDS - 1);
        state.shard.set(assigned);
        assigned
      }
    }) {
      Ok(index) => index,
      Err(_) => {
        let stack_anchor: usize = 0;
        let address = (&stack_anchor as *const usize) as usize;
        (address >> 12) & (NUM_SHARDS - 1)
      }
    }
  }

  #[inline(always)]
  fn record_allocation(bytes: usize, slab_hit: bool) {
    let _ = THREAD_STATE.try_with(|state| {
      let count = state.heap_allocations.get().wrapping_add(1);
      state.heap_allocations.set(count);
      let total = state.heap_bytes.get().wrapping_add(bytes as u64);
      state.heap_bytes.set(total);
      if slab_hit {
        let hits = state.slab_hits.get().wrapping_add(1);
        state.slab_hits.set(hits);
      }
    });
  }

  #[inline]
  pub fn heap_allocations() -> u64 {
    THREAD_STATE
      .try_with(|state| state.heap_allocations.get())
      .unwrap_or(0)
  }

  #[inline]
  pub fn heap_bytes() -> u64 {
    THREAD_STATE
      .try_with(|state| state.heap_bytes.get())
      .unwrap_or(0)
  }

  #[inline]
  pub fn slab_hits() -> u64 {
    THREAD_STATE
      .try_with(|state| state.slab_hits.get())
      .unwrap_or(0)
  }

  #[inline]
  pub fn reset_thread_counters() {
    let _ = THREAD_STATE.try_with(|state| {
      state.heap_allocations.set(0);
      state.heap_bytes.set(0);
      state.slab_hits.set(0);
    });
  }

  #[inline(always)]
  fn size_to_class(size: usize) -> usize {
    if size <= 128 {
      (size - 1) >> 4
    } else if size <= 160 {
      8
    } else if size <= 192 {
      9
    } else if size <= 256 {
      10
    } else if size <= 384 {
      11
    } else if size <= 512 {
      12
    } else if size <= 1024 {
      13
    } else {
      14
    }
  }

  #[inline(always)]
  pub fn classify_layout(layout: Layout) -> Option<usize> {
    let size = layout.size();
    if size == 0 || size > MAX_SLAB_SIZE {
      return None;
    }
    let class_index = size_to_class(size);
    if layout.align() <= super::FATE_SLAB_CLASS_ALIGNS[class_index] {
      Some(class_index)
    } else {
      None
    }
  }

  // SAFETY: Caller holds shard lock; slab and *head are valid headers.
  #[inline(always)]
  unsafe fn list_push(head: &mut *mut SlabHeader, slab: *mut SlabHeader) {
    let old_head = *head;
    (*slab).prev = null_mut();
    (*slab).next = old_head;
    if !old_head.is_null() {
      (*old_head).prev = slab;
    }
    *head = slab;
  }

  // SAFETY: Caller holds shard lock; slab is linked in or detached.
  #[inline(always)]
  unsafe fn list_remove(
    head: &mut *mut SlabHeader,
    slab: *mut SlabHeader,
  ) {
    let prev = (*slab).prev;
    let next = (*slab).next;
    if !prev.is_null() {
      (*prev).next = next;
    } else if *head == slab {
      *head = next;
    }
    if !next.is_null() {
      (*next).prev = prev;
    }
    (*slab).prev = null_mut();
    (*slab).next = null_mut();
  }

  // SAFETY: Caller holds shard lock; head is a valid slab list.
  #[inline(always)]
  unsafe fn list_pop(head: &mut *mut SlabHeader) -> *mut SlabHeader {
    let slab = *head;
    if !slab.is_null() {
      list_remove(head, slab);
    }
    slab
  }

  // SAFETY: Caller holds shard lock; slab has live_count < capacity.
  #[inline(always)]
  unsafe fn pop_slot_from_slab(slab: *mut SlabHeader) -> *mut u8 {
    let free = (*slab).free_head;
    if !free.is_null() {
      (*slab).free_head = *(free as *const *mut u8);
      (*slab).live_count = (*slab).live_count.wrapping_add(1);
      return free;
    }
    let offset = (*slab).bump_offset as usize;
    if offset >= (*slab).bump_limit as usize {
      return null_mut();
    }
    let next_offset = (*slab).bump_offset.wrapping_add((*slab).slot_size);
    (*slab).bump_offset = next_offset;
    (*slab).live_count = (*slab).live_count.wrapping_add(1);
    (slab as *mut u8).add(offset)
  }

  #[inline]
  fn allocate_from_slab(class_index: usize) -> *mut u8 {
    let shard_index = current_shard_index();
    let shard = &SHARDS[shard_index];
    shard.acquire();
    // SAFETY: shard.acquire() serializes mutable access to shard.bins.
    let slot = unsafe {
      let bins = &mut *shard.bins.get();
      let bin = &mut bins[class_index];
      if !bin.partial_head.is_null() {
        let slab = bin.partial_head;
        let ptr = pop_slot_from_slab(slab);
        if !ptr.is_null() && (*slab).live_count >= (*slab).capacity {
          list_remove(&mut bin.partial_head, slab);
          (*slab).list_state = STATE_FULL;
        }
        ptr
      } else if !bin.empty_head.is_null() {
        let slab = list_pop(&mut bin.empty_head);
        bin.empty_count = bin.empty_count.saturating_sub(1);
        let ptr = pop_slot_from_slab(slab);
        if !ptr.is_null() {
          if (*slab).live_count >= (*slab).capacity {
            (*slab).list_state = STATE_FULL;
          } else {
            (*slab).list_state = STATE_PARTIAL;
            list_push(&mut bin.partial_head, slab);
          }
        }
        ptr
      } else {
        null_mut()
      }
    };
    shard.release();
    if !slot.is_null() {
      return slot;
    }
    allocate_fresh_slab(shard_index, class_index)
  }

  #[cold]
  fn allocate_fresh_slab(shard_index: usize, class_index: usize) -> *mut u8 {
    let layout = match Layout::from_size_align(SLAB_SIZE, SLAB_SIZE) {
      Ok(valid) => valid,
      Err(_) => return null_mut(),
    };
    // SAFETY: layout has non-zero size 16384 and alignment 16384.
    let raw = unsafe { System.alloc(layout) };
    if raw.is_null() {
      return null_mut();
    }
    if ((raw as usize) & SLAB_OFFSET_MASK) != 0 {
      // SAFETY: raw was just returned by System.alloc(layout).
      unsafe { System.dealloc(raw, layout) };
      return null_mut();
    }
    let slot_size = super::FATE_SLAB_CLASS_SIZES[class_index];
    let data_offset = super::FATE_SLAB_CLASS_DATA_OFFSETS[class_index];
    let capacity = super::FATE_SLAB_CLASS_CAPACITIES[class_index];
    let bump_limit = data_offset + capacity * slot_size;
    let slab = raw as *mut SlabHeader;
    // SAFETY: raw is 16384-aligned and uniquely owned before publication.
    let first_slot = unsafe {
      slab.write(SlabHeader {
        magic: SLAB_MAGIC,
        free_head: null_mut(),
        prev: null_mut(),
        next: null_mut(),
        class_index: class_index as u16,
        owner_shard: shard_index as u16,
        slot_size: slot_size as u16,
        capacity: capacity as u16,
        live_count: 1,
        bump_offset: (data_offset + slot_size) as u16,
        bump_limit: bump_limit as u16,
        list_state: STATE_PARTIAL,
        _reserved: 0,
      });
      raw.add(data_offset)
    };
    let shard = &SHARDS[shard_index];
    shard.acquire();
    // SAFETY: shard.acquire() serializes access to shard.bins.
    unsafe {
      let bins = &mut *shard.bins.get();
      list_push(&mut bins[class_index].partial_head, slab);
    }
    shard.release();
    first_slot
  }

  #[inline]
  fn deallocate_to_slab(ptr: *mut u8, class_index: usize) {
    let offset_in_slab = (ptr as usize) & SLAB_OFFSET_MASK;
    let slab = ptr.wrapping_sub(offset_in_slab) as *mut SlabHeader;
    // SAFETY: ptr is live so live_count >= 1; magic/owner are immutable.
    let (magic, owner_shard) = unsafe {
      ((*slab).magic, (*slab).owner_shard as usize)
    };
    if magic != SLAB_MAGIC || owner_shard >= NUM_SHARDS {
      return;
    }
    let shard = &SHARDS[owner_shard];
    shard.acquire();
    // SAFETY: shard.acquire() serializes access to slab and shard.bins.
    let slab_to_release: *mut u8 = unsafe {
      let valid = (*slab).magic == SLAB_MAGIC
        && ((*slab).class_index as usize) == class_index
        && (*slab).live_count > 0;
      if !valid {
        null_mut()
      } else {
        *(ptr as *mut *mut u8) = (*slab).free_head;
        (*slab).free_head = ptr;
        (*slab).live_count -= 1;
        let bins = &mut *shard.bins.get();
        let bin = &mut bins[class_index];
        if (*slab).list_state == STATE_FULL {
          (*slab).list_state = STATE_PARTIAL;
          list_push(&mut bin.partial_head, slab);
          null_mut()
        } else if (*slab).live_count == 0 {
          if (*slab).list_state == STATE_PARTIAL {
            list_remove(&mut bin.partial_head, slab);
          }
          if bin.empty_count < MAX_CACHED_EMPTY_PER_CLASS {
            let start = super::FATE_SLAB_CLASS_DATA_OFFSETS[class_index];
            (*slab).free_head = null_mut();
            (*slab).bump_offset = start as u16;
            (*slab).list_state = STATE_EMPTY;
            list_push(&mut bin.empty_head, slab);
            bin.empty_count += 1;
            null_mut()
          } else {
            (*slab).magic = 0;
            slab as *mut u8
          }
        } else {
          null_mut()
        }
      }
    };
    shard.release();
    if !slab_to_release.is_null() {
      if let Ok(layout) = Layout::from_size_align(SLAB_SIZE, SLAB_SIZE) {
        // SAFETY: slab_to_release is empty, unlinked, from System.
        unsafe { System.dealloc(slab_to_release, layout) };
      }
    }
  }

  // SAFETY: Honors GlobalAlloc size, alignment, zeroing, and realloc.
  unsafe impl GlobalAlloc for super::FateSlabAllocator {
    // SAFETY: Guards zero-size layouts before slabs or System.
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
      let size = layout.size();
      if size == 0 {
        return layout.align() as *mut u8;
      }
      if let Some(class_index) = classify_layout(layout) {
        if slab_is_active_or_lock() {
          let ptr = allocate_from_slab(class_index);
          if !ptr.is_null() {
            record_allocation(size, true);
          }
          return ptr;
        }
      }
      // SAFETY: size > 0 and layout is valid per GlobalAlloc::alloc.
      let ptr = unsafe { System.alloc(layout) };
      if !ptr.is_null() {
        record_allocation(size, false);
      }
      ptr
    }

    // SAFETY: Routes slab pointers to slab and others to System.
    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
      if ptr.is_null() || layout.size() == 0 {
        return;
      }
      if let Some(class_index) = classify_layout(layout) {
        if SLAB_MODE.load(Ordering::Acquire) == 1 {
          deallocate_to_slab(ptr, class_index);
          return;
        }
      }
      // SAFETY: ptr was allocated by System with matching layout.
      unsafe { System.dealloc(ptr, layout) };
    }

    // SAFETY: Zeroes slab slots or delegates non-slab layouts to System.
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
      let size = layout.size();
      if size == 0 {
        return layout.align() as *mut u8;
      }
      if let Some(class_index) = classify_layout(layout) {
        if slab_is_active_or_lock() {
          let ptr = allocate_from_slab(class_index);
          if !ptr.is_null() {
            // SAFETY: ptr is a fresh slot with at least size bytes.
            unsafe { std::ptr::write_bytes(ptr, 0, size) };
            record_allocation(size, true);
          }
          return ptr;
        }
      }
      // SAFETY: size > 0 and layout is valid for System.alloc_zeroed.
      let ptr = unsafe { System.alloc_zeroed(layout) };
      if !ptr.is_null() {
        record_allocation(size, false);
      }
      ptr
    }

    // SAFETY: Preserves prefix bytes across slab and System transitions.
    #[inline]
    unsafe fn realloc(
      &self,
      ptr: *mut u8,
      layout: Layout,
      new_size: usize,
    ) -> *mut u8 {
      if new_size == 0 {
        self.dealloc(ptr, layout);
        return layout.align() as *mut u8;
      }
      let new_layout = match Layout::from_size_align(new_size, layout.align()) {
        Ok(valid) => valid,
        Err(_) => return null_mut(),
      };
      if layout.size() == 0 {
        return self.alloc(new_layout);
      }
      let slab_active = SLAB_MODE.load(Ordering::Acquire) == 1;
      let old_class = if slab_active { classify_layout(layout) } else { None };
      let new_class = if slab_active {
        classify_layout(new_layout)
      } else if let Some(candidate) = classify_layout(new_layout) {
        if slab_is_active_or_lock() { Some(candidate) } else { None }
      } else {
        None
      };
      if old_class.is_some() && old_class == new_class {
        return ptr;
      }
      if old_class.is_none() && new_class.is_none() {
        // SAFETY: Neither layout is slab-routed; ptr came from System.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
          record_allocation(new_size, false);
        }
        return new_ptr;
      }
      let new_ptr = self.alloc(new_layout);
      if new_ptr.is_null() {
        return null_mut();
      }
      let copy_len = layout.size().min(new_size);
      if copy_len > 0 && !ptr.is_null() {
        // SAFETY: ptr and new_ptr are disjoint for copy_len bytes.
        unsafe { std::ptr::copy_nonoverlapping(ptr, new_ptr, copy_len) };
      }
      self.dealloc(ptr, layout);
      new_ptr
    }
  }
}
// === END FATE SLAB ALLOCATOR ===

#[global_allocator]
static FATE_TEST_GLOBAL_ALLOCATOR: FateSlabAllocator = FateSlabAllocator;

use std::alloc::{GlobalAlloc, Layout};
use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::thread;

fn pattern_byte(block_id: usize, byte_index: usize) -> u8 {
  ((block_id.wrapping_mul(131).wrapping_add(byte_index.wrapping_mul(17))) & 0xFF) as u8
}

#[test]
fn test_all_15_size_classes_integrity_and_isolation() {
  for class_index in 0..FATE_SLAB_CLASS_COUNT {
    let slot_size = FATE_SLAB_CLASS_SIZES[class_index];
    let slot_align = FATE_SLAB_CLASS_ALIGNS[class_index];
    let data_offset = FATE_SLAB_CLASS_DATA_OFFSETS[class_index];
    let capacity = FATE_SLAB_CLASS_CAPACITIES[class_index];
    let layout = Layout::from_size_align(slot_size, slot_align).unwrap();

    // Allocate across >= 4 full 16 KiB slabs to exercise partial -> full,
    // multi-slab partial chains, empty caching, and excess slab unmapping.
    let live_target = capacity * 4 + 17;
    let mut blocks: Vec<(*mut u8, usize)> = Vec::with_capacity(live_target);

    for id in 0..live_target {
      // SAFETY: `layout` has non-zero size and power-of-two alignment.
      let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout) };
      assert!(!ptr.is_null(), "OOM in class {class_index} slot {id}");
      assert_eq!(
        (ptr as usize) % slot_align,
        0,
        "misaligned pointer for class {class_index} (align {slot_align})"
      );
      let offset_in_slab = (ptr as usize) & (FATE_SLAB_SIZE - 1);
      assert!(
        offset_in_slab >= data_offset,
        "slot overlapped header in class {class_index}: offset {offset_in_slab} < {data_offset}"
      );
      assert_eq!(
        (offset_in_slab - data_offset) % slot_size,
        0,
        "slot offset not aligned to slot_size in class {class_index}"
      );
      // SAFETY: `ptr` owns `slot_size` writable bytes.
      let slice = unsafe { std::slice::from_raw_parts_mut(ptr, slot_size) };
      for (byte_index, byte) in slice.iter_mut().enumerate() {
        *byte = pattern_byte(id + class_index * 10_000, byte_index);
      }
      blocks.push((ptr, id + class_index * 10_000));
    }

    // Verify zero overlap / corruption across all simultaneously live blocks.
    for &(ptr, block_id) in &blocks {
      // SAFETY: `ptr` is live and valid for `slot_size` bytes.
      let slice = unsafe { std::slice::from_raw_parts(ptr, slot_size) };
      for (byte_index, &byte) in slice.iter().enumerate() {
        assert_eq!(
          byte,
          pattern_byte(block_id, byte_index),
          "memory corruption in class {class_index} block {block_id} byte {byte_index}"
        );
      }
    }

    // Free even-indexed blocks (triggers full -> partial and intrusive freelist),
    // then reallocate replacements to verify freelist reuse.
    let mut survivors: Vec<(*mut u8, usize)> = Vec::with_capacity(live_target);
    for (idx, (ptr, block_id)) in blocks.into_iter().enumerate() {
      if idx % 2 == 0 {
        // SAFETY: `ptr` was allocated with `layout`.
        unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
      } else {
        survivors.push((ptr, block_id));
      }
    }

    for extra in 0..(capacity + 5) {
      let block_id = 900_000 + class_index * 10_000 + extra;
      // SAFETY: `layout` has non-zero size and alignment.
      let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout) };
      assert!(!ptr.is_null());
      assert_eq!((ptr as usize) % slot_align, 0);
      // SAFETY: `ptr` owns `slot_size` writable bytes.
      let slice = unsafe { std::slice::from_raw_parts_mut(ptr, slot_size) };
      for (byte_index, byte) in slice.iter_mut().enumerate() {
        *byte = pattern_byte(block_id, byte_index);
      }
      survivors.push((ptr, block_id));
    }

    // Verify all survivors and replacements before freeing everything.
    for (ptr, block_id) in survivors {
      // SAFETY: `ptr` is live and valid for `slot_size` bytes.
      let slice = unsafe { std::slice::from_raw_parts(ptr, slot_size) };
      for (byte_index, &byte) in slice.iter().enumerate() {
        assert_eq!(byte, pattern_byte(block_id, byte_index));
      }
      // SAFETY: `ptr` was allocated with `layout`.
      unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
    }
  }
}

#[test]
fn test_alloc_zeroed_clears_recycled_dirty_slab_slots() {
  let sizes = [1usize, 16, 32, 48, 64, 96, 128, 192, 256, 384, 512, 1024, 2048, 4096, 20480];
  for &size in &sizes {
    let layout = Layout::from_size_align(size, 8).unwrap();
    let mut dirty = Vec::with_capacity(16);
    for _ in 0..16 {
      // SAFETY: `layout` is valid and non-zero.
      let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout) };
      assert!(!ptr.is_null());
      // SAFETY: `ptr` owns `size` writable bytes.
      unsafe { std::ptr::write_bytes(ptr, 0xA5, size) };
      dirty.push(ptr);
    }
    for ptr in dirty {
      // SAFETY: `ptr` was allocated with `layout`.
      unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
    }
    for _ in 0..16 {
      // SAFETY: `layout` is valid and non-zero.
      let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc_zeroed(layout) };
      assert!(!ptr.is_null());
      // SAFETY: `ptr` is initialized with zeros for `size` bytes.
      let slice = unsafe { std::slice::from_raw_parts(ptr, size) };
      assert!(slice.iter().all(|&b| b == 0), "non-zero byte in alloc_zeroed({size})");
      // SAFETY: `ptr` was allocated with `layout`.
      unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
    }
  }
}

#[test]
fn test_alignment_guarantees_and_overaligned_system_bypass() {
  // Every valid power-of-two alignment <= class_align routes cleanly through slabs.
  for class_index in 0..FATE_SLAB_CLASS_COUNT {
    let size = FATE_SLAB_CLASS_SIZES[class_index];
    let max_align = FATE_SLAB_CLASS_ALIGNS[class_index];
    let mut align = 1usize;
    while align <= max_align {
      let layout = Layout::from_size_align(size, align).unwrap();
      // SAFETY: `layout` is valid and non-zero.
      let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout) };
      assert!(!ptr.is_null());
      assert_eq!((ptr as usize) % align, 0);
      // SAFETY: `ptr` owns `size` bytes.
      unsafe { std::ptr::write_bytes(ptr, 0x5C, size) };
      // SAFETY: `ptr` was allocated with `layout`.
      unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
      align <<= 1;
    }
  }

  // Over-aligned small layouts and >2048B large layouts bypass slabs cleanly to System.
  let bypass_cases: &[(usize, usize)] = &[
    (16, 32),
    (16, 64),
    (16, 256),
    (16, 4096),
    (16, 16384),
    (48, 32),
    (80, 32),
    (96, 64),
    (112, 32),
    (160, 64),
    (192, 128),
    (384, 256),
    (2049, 8),
    (4096, 64),
    (16384, 4096),
    (65536, 16384),
  ];

  for &(size, align) in bypass_cases {
    let layout = Layout::from_size_align(size, align).unwrap();
    // SAFETY: `layout` is valid and non-zero.
    let ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout) };
    assert!(!ptr.is_null());
    assert_eq!(
      (ptr as usize) % align,
      0,
      "bypass alignment failed for ({size}, {align})"
    );
    // SAFETY: `ptr` owns `size` bytes.
    let slice = unsafe { std::slice::from_raw_parts_mut(ptr, size) };
    for (i, byte) in slice.iter_mut().enumerate() {
      *byte = pattern_byte(size ^ align, i);
    }
    for (i, &byte) in slice.iter().enumerate() {
      assert_eq!(byte, pattern_byte(size ^ align, i));
    }
    // SAFETY: `ptr` was allocated with `layout`.
    unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, layout) };
  }
}

#[test]
fn test_realloc_across_same_class_cross_class_and_system_boundaries() {
  // 1. Same-class growth stays in-place without moving the pointer.
  let layout17 = Layout::from_size_align(17, 16).unwrap();
  // SAFETY: valid layout.
  let p1 = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(layout17) };
  assert!(!p1.is_null());
  // SAFETY: `p1` owns 17 bytes.
  unsafe {
    for i in 0..17 {
      *p1.add(i) = (i as u8).wrapping_add(11);
    }
  }
  // SAFETY: `p1` came from `layout17`; new_size 32 stays in class 1 (32B).
  let p2 = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.realloc(p1, layout17, 32) };
  assert_eq!(p2, p1, "same-class realloc should succeed in place");
  // SAFETY: `p2` owns 32 bytes and preserved the first 17 bytes.
  unsafe {
    for i in 0..17 {
      assert_eq!(*p2.add(i), (i as u8).wrapping_add(11));
    }
    FATE_TEST_GLOBAL_ALLOCATOR.dealloc(p2, Layout::from_size_align(32, 16).unwrap());
  }

  // 2. Chain: small -> larger small -> large -> larger large -> small -> tiny.
  let steps: &[usize] = &[12, 28, 48, 90, 190, 380, 1000, 2048, 4096, 12000, 3000, 512, 64, 16];
  let mut cur_size = steps[0];
  let mut cur_layout = Layout::from_size_align(cur_size, 8).unwrap();
  // SAFETY: valid layout.
  let mut ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(cur_layout) };
  assert!(!ptr.is_null());
  // SAFETY: `ptr` owns `cur_size` bytes.
  unsafe {
    for i in 0..cur_size {
      *ptr.add(i) = pattern_byte(77, i);
    }
  }

  for &next_size in &steps[1..] {
    let preserved = cur_size.min(next_size);
    // SAFETY: `ptr` is valid for `cur_layout`.
    let next_ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.realloc(ptr, cur_layout, next_size) };
    assert!(!next_ptr.is_null());
    assert_eq!((next_ptr as usize) % 8, 0);
    // SAFETY: `next_ptr` owns `next_size` bytes and preserved `preserved` prefix bytes.
    unsafe {
      for i in 0..preserved {
        assert_eq!(
          *next_ptr.add(i),
          pattern_byte(77, i),
          "prefix corrupted across realloc {cur_size} -> {next_size} at byte {i}"
        );
      }
      for i in preserved..next_size {
        *next_ptr.add(i) = pattern_byte(77, i);
      }
    }
    ptr = next_ptr;
    cur_size = next_size;
    cur_layout = Layout::from_size_align(cur_size, 8).unwrap();
  }
  // SAFETY: `ptr` is valid for `cur_layout`.
  unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(ptr, cur_layout) };

  // 3. Over-aligned System <-> slab transitions at align=64:
  //    (16, 64) [System] -> (64, 64) [slab class 3] -> (48, 64) [System] -> (192, 64) [slab class 9] -> (4096, 64) [System]
  let aligned_steps: &[usize] = &[16, 64, 48, 192, 4096, 64];
  let mut a_size = aligned_steps[0];
  let mut a_layout = Layout::from_size_align(a_size, 64).unwrap();
  // SAFETY: valid layout.
  let mut a_ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.alloc(a_layout) };
  assert!(!a_ptr.is_null());
  assert_eq!((a_ptr as usize) % 64, 0);
  // SAFETY: `a_ptr` owns `a_size` bytes.
  unsafe {
    for i in 0..a_size {
      *a_ptr.add(i) = pattern_byte(313, i);
    }
  }
  for &next_size in &aligned_steps[1..] {
    let preserved = a_size.min(next_size);
    // SAFETY: `a_ptr` is valid for `a_layout`.
    let next_ptr = unsafe { FATE_TEST_GLOBAL_ALLOCATOR.realloc(a_ptr, a_layout, next_size) };
    assert!(!next_ptr.is_null());
    assert_eq!((next_ptr as usize) % 64, 0);
    // SAFETY: `next_ptr` owns `next_size` bytes.
    unsafe {
      for i in 0..preserved {
        assert_eq!(*next_ptr.add(i), pattern_byte(313, i));
      }
      for i in preserved..next_size {
        *next_ptr.add(i) = pattern_byte(313, i);
      }
    }
    a_ptr = next_ptr;
    a_size = next_size;
    a_layout = Layout::from_size_align(a_size, 64).unwrap();
  }
  // SAFETY: `a_ptr` is valid for `a_layout`.
  unsafe { FATE_TEST_GLOBAL_ALLOCATOR.dealloc(a_ptr, a_layout) };
}

struct CrossThreadPayload {
  origin_thread: usize,
  sequence: usize,
  fixed: Box<[u8; 24]>,
  buffer: Vec<u8>,
  label: String,
  map: HashMap<u64, String>,
}

#[test]
fn test_sixteen_thread_cross_thread_alloc_drop_stress() {
  const THREADS: usize = 16;
  const ITEMS_PER_THREAD: usize = 2_000;
  // Each payload holds Box + Vec + String + HashMap (>= 5 allocations) -> >160,000 cross-thread alloc/drop pairs.

  let mut senders = Vec::with_capacity(THREADS);
  let mut receivers = Vec::with_capacity(THREADS);
  for _ in 0..THREADS {
    let (tx, rx) = mpsc::channel::<CrossThreadPayload>();
    senders.push(tx);
    receivers.push(Some(rx));
  }

  let shared_arc = Arc::new(vec![0x5Au8; 512]);
  let mut handles = Vec::with_capacity(THREADS);

  for tid in 0..THREADS {
    let tx = senders[(tid + 1) % THREADS].clone();
    let rx = receivers[tid].take().unwrap();
    let arc_clone = Arc::clone(&shared_arc);

    handles.push(thread::spawn(move || {
      fate_reset_thread_heap_counters();
      let sizes = [16usize, 32, 48, 64, 96, 128, 192, 256, 384, 512, 1024, 2048, 3072];

      for seq in 0..ITEMS_PER_THREAD {
        let len = sizes[(tid + seq) % sizes.len()];
        let tag = ((tid * 31 + seq) & 0xFF) as u8;
        let fixed = Box::new([tag; 24]);
        let buffer = vec![tag; len];
        let label = format!("thread-{tid}-item-{seq}-payload");
        let mut map = HashMap::with_capacity(4);
        map.insert(seq as u64, format!("v-{tid}-{seq}"));
        map.insert((seq + 1) as u64, String::from("slab-ok"));

        let payload = CrossThreadPayload {
          origin_thread: tid,
          sequence: seq,
          fixed,
          buffer,
          label,
          map,
        };
        tx.send(payload).unwrap();

        // Interleave receiving and dropping allocations owned by the neighbor thread.
        if let Ok(incoming) = rx.try_recv() {
          let expected_tag = ((incoming.origin_thread * 31 + incoming.sequence) & 0xFF) as u8;
          assert_eq!(incoming.fixed[0], expected_tag);
          assert_eq!(incoming.fixed[23], expected_tag);
          assert_eq!(incoming.buffer[0], expected_tag);
          assert_eq!(incoming.buffer[incoming.buffer.len() - 1], expected_tag);
          assert!(incoming.label.starts_with("thread-"));
          assert_eq!(
            incoming.map.get(&((incoming.sequence + 1) as u64)).map(String::as_str),
            Some("slab-ok")
          );
          drop(incoming);
        }
      }

      drop(tx);
      assert_eq!(arc_clone.len(), 512);
      assert_eq!(arc_clone[0], 0x5A);

      // Drain remaining cross-thread payloads from the upstream thread.
      let mut received_count = 0usize;
      while let Ok(incoming) = rx.recv() {
        let expected_tag = ((incoming.origin_thread * 31 + incoming.sequence) & 0xFF) as u8;
        assert_eq!(incoming.fixed[0], expected_tag);
        assert_eq!(incoming.buffer[0], expected_tag);
        received_count += 1;
        drop(incoming);
      }

      let (allocs, bytes, hits) = fate_slab_stats();
      assert!(allocs >= ITEMS_PER_THREAD as u64 * 4);
      assert!(bytes >= ITEMS_PER_THREAD as u64 * 64);
      assert!(hits >= ITEMS_PER_THREAD as u64 * 3);
      received_count
    }));
  }

  // Drop extra sender clones so every channel closes cleanly once producers finish.
  drop(senders);

  for handle in handles {
    handle.join().expect("worker thread panicked during 16-thread stress test");
  }
}

#[test]
fn test_thread_spawn_exit_orphan_slab_cleanup() {
  const WAVES: usize = 64;
  const BOXES_PER_THREAD: usize = 128;

  let (tx, rx) = mpsc::channel::<(usize, Vec<Box<[u8; 64]>>, Vec<Vec<u8>>)>();

  // Spawn and join 64 short-lived threads whose allocations outlive the creating thread.
  for wave in 0..WAVES {
    let sender = tx.clone();
    let handle = thread::spawn(move || {
      let tag = (wave as u8).wrapping_mul(7).wrapping_add(1);
      let mut boxes = Vec::with_capacity(BOXES_PER_THREAD);
      for _ in 0..BOXES_PER_THREAD {
        boxes.push(Box::new([tag; 64]));
      }
      let mut vecs = Vec::with_capacity(FATE_SLAB_CLASS_COUNT);
      for &size in &FATE_SLAB_CLASS_SIZES {
        vecs.push(vec![tag; size]);
      }
      sender.send((wave, boxes, vecs)).unwrap();
    });
    handle.join().expect("short-lived allocator thread panicked");
  }
  drop(tx);

  // All 64 creator threads have now exited and torn down TLS.
  // Verify every single orphaned allocation is intact, then drop on the main thread.
  let mut collected = Vec::with_capacity(WAVES);
  while let Ok(batch) = rx.recv() {
    collected.push(batch);
  }
  assert_eq!(collected.len(), WAVES);

  for (wave, boxes, vecs) in collected {
    let tag = (wave as u8).wrapping_mul(7).wrapping_add(1);
    assert_eq!(boxes.len(), BOXES_PER_THREAD);
    for boxed in boxes {
      assert_eq!(boxed[0], tag);
      assert_eq!(boxed[63], tag);
    }
    assert_eq!(vecs.len(), FATE_SLAB_CLASS_COUNT);
    for (idx, buf) in vecs.into_iter().enumerate() {
      assert_eq!(buf.len(), FATE_SLAB_CLASS_SIZES[idx]);
      assert_eq!(buf[0], tag);
      assert_eq!(buf[buf.len() - 1], tag);
    }
  }

  // Subsequent wave reuses the same static shards cleanly after orphan reclamation.
  for wave in 0..16 {
    let handle = thread::spawn(move || {
      let mut items: Vec<Box<[u8; 64]>> = Vec::with_capacity(64);
      for i in 0..64 {
        items.push(Box::new([(wave + i) as u8; 64]));
      }
      for (i, item) in items.iter().enumerate() {
        assert_eq!(item[0], (wave + i) as u8);
      }
    });
    handle.join().expect("post-cleanup wave panicked");
  }
}

#[test]
fn test_per_thread_counters_monotonic_and_accurate() {
  let handle = thread::spawn(|| {
    assert!(fate_slab_is_active());
    fate_reset_thread_heap_counters();
    assert_eq!(fate_slab_stats(), (0, 0, 0));

    let b = std::hint::black_box(Box::new([9u8; 64]));
    let (a1, bytes1, h1) = fate_slab_stats();
    assert_eq!(a1, 1);
    assert_eq!(bytes1, 64);
    assert_eq!(h1, 1);

    let v: Vec<u8> = std::hint::black_box(Vec::with_capacity(200));
    let (a2, bytes2, h2) = fate_slab_stats();
    assert_eq!(a2, 2);
    assert_eq!(bytes2, 64 + 200);
    assert_eq!(h2, 2);

    let s = std::hint::black_box(String::from("per-thread-slab-counter-accuracy"));
    let (a3, bytes3, h3) = fate_slab_stats();
    assert_eq!(a3, 3);
    assert_eq!(bytes3, 64 + 200 + 32);
    assert_eq!(h3, 3);

    // Large >2048B allocation routes to System: increments allocs & bytes, NOT slab_hits.
    let large: Vec<u8> = std::hint::black_box(Vec::with_capacity(4096));
    let (a4, bytes4, h4) = fate_slab_stats();
    assert_eq!(a4, 4);
    assert_eq!(bytes4, 64 + 200 + 32 + 4096);
    assert_eq!(h4, 3);

    assert_eq!(fate_heap_allocations(), a4);
    assert_eq!(fate_heap_bytes(), bytes4);
    assert_eq!(fate_slab_hits(), h4);
    assert!(!fate_slab_disable_cache());

    // Keep values live past counter reads.
    assert_eq!(b[0], 9);
    assert_eq!(v.capacity(), 200);
    assert_eq!(s.len(), 32);
    assert_eq!(large.capacity(), 4096);
  });

  handle.join().expect("counter accuracy thread panicked");
}

#[test]
fn test_shard_contention_above_64_concurrent_threads() {
  // Spawn 96 concurrent threads (> FATE_SLAB_SHARD_COUNT = 64) to exercise
  // contended shard locking, spin-yield backoff, and simultaneous slab reuse.
  const THREADS: usize = 96;
  let barrier = Arc::new(std::sync::Barrier::new(THREADS));
  let mut handles = Vec::with_capacity(THREADS);

  for tid in 0..THREADS {
    let gate = Arc::clone(&barrier);
    handles.push(thread::spawn(move || {
      gate.wait();
      let mut ring: Vec<Vec<u8>> = Vec::with_capacity(64);
      for step in 0..250usize {
        let len = FATE_SLAB_CLASS_SIZES[(tid + step) % FATE_SLAB_CLASS_COUNT];
        let tag = ((tid + step) & 0xFF) as u8;
        let buf = vec![tag; len];
        assert_eq!(buf[0], tag);
        assert_eq!(buf[len - 1], tag);
        ring.push(buf);
        if ring.len() >= 32 {
          ring.swap_remove(step % ring.len());
        }
      }
      for buf in ring {
        assert!(!buf.is_empty());
      }
    }));
  }

  for handle in handles {
    handle.join().expect("contended shard worker panicked");
  }
}

#[test]
fn test_zero_size_global_alloc_edge_cases() {
  let zero1 = Layout::from_size_align(0, 1).unwrap();
  let zero64 = Layout::from_size_align(0, 64).unwrap();
  // SAFETY: exercising defensive zero-size guards directly.
  unsafe {
    let p1 = FATE_TEST_GLOBAL_ALLOCATOR.alloc(zero1);
    assert_eq!((p1 as usize) % 1, 0);
    FATE_TEST_GLOBAL_ALLOCATOR.dealloc(p1, zero1);

    let p64 = FATE_TEST_GLOBAL_ALLOCATOR.alloc_zeroed(zero64);
    assert_eq!((p64 as usize) % 64, 0);

    // realloc from zero -> 64 -> zero.
    let grown = FATE_TEST_GLOBAL_ALLOCATOR.realloc(p64, zero64, 64);
    assert!(!grown.is_null());
    assert_eq!((grown as usize) % 64, 0);
    std::ptr::write_bytes(grown, 0x33, 64);
    let shrunk = FATE_TEST_GLOBAL_ALLOCATOR.realloc(
      grown,
      Layout::from_size_align(64, 64).unwrap(),
      0,
    );
    assert_eq!((shrunk as usize) % 64, 0);
  }
}
