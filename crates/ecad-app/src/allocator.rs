//! The web version's memory allocator. `std`'s there is one heap behind one
//! lock that spins, as a page's thread can't wait: with a job on every core
//! the threads mostly fought over it, and Route on twelve was slower than on
//! one. This keeps blocks of common sizes in front of it. Each thread has two
//! short lists of free ones for each size, and trades whole lists with a
//! shared store, so threads seldom meet. Blocks kept are used again for the
//! same size and never go back to the heap; larger ones go straight to it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

/// Every block's size is a multiple of this, and its address too.
const GRAIN: usize = 16;
/// The largest block kept.
const LARGEST: usize = 32 * 1024;
/// How many sizes there are: by [`GRAIN`] to 256, then four to a doubling.
const SIZES: usize = 44;

/// The size a request for `size` bytes gets, as its number and in bytes.
/// `None` when it's the heap's.
fn size_for(layout: Layout) -> Option<(usize, usize)> {
    let size = layout.size();
    if size > LARGEST || layout.align() > GRAIN {
        return None;
    }
    let last = size.max(1) - 1;
    if last < 256 {
        return Some((last / GRAIN, (last / GRAIN + 1) * GRAIN));
    }
    let doubling = last.ilog2() as usize;
    let step = 1 << (doubling - 2);
    let part = (last - (1 << doubling)) / step;
    let bytes = (1 << doubling) + (part + 1) * step;
    Some((16 + (doubling - 8) * 4 + part, bytes))
}

/// How many blocks of `bytes` make a full list.
fn full(bytes: usize) -> usize {
    (LARGEST / bytes).clamp(2, 64)
}

/// What a free block holds.
struct Free {
    next: *mut Free,
    /// In the first block of a list in the store: the next list there.
    next_list: *mut Free,
}

#[derive(Clone, Copy)]
struct List {
    first: *mut Free,
    len: usize,
}

const EMPTY: List = List {
    first: null_mut(),
    len: 0,
};

/// A thread's free blocks of one size: `now` is used, and `spare` is empty or
/// full, so a thread taking and freeing by turns doesn't trade each time.
#[derive(Clone, Copy)]
struct Stock {
    now: List,
    spare: List,
}

thread_local! {
    // Nothing to drop, so it's there for as long as its thread is.
    static STOCKS: UnsafeCell<[Stock; SIZES]> = const {
        UnsafeCell::new([Stock { now: EMPTY, spare: EMPTY }; SIZES])
    };
}

/// Full lists of one size, for any thread.
struct Store {
    taken: AtomicBool,
    lists: UnsafeCell<*mut Free>,
}

// SAFETY: `lists` is used only in `Store::with`, by one thread at a time.
unsafe impl Sync for Store {}

static STORES: [Store; SIZES] = [const {
    Store {
        taken: AtomicBool::new(false),
        lists: UnsafeCell::new(null_mut()),
    }
}; SIZES];

impl Store {
    /// `f` of the lists, held for the few steps it takes.
    fn with<R>(&self, f: impl FnOnce(&mut *mut Free) -> R) -> R {
        while self.taken.swap(true, Ordering::Acquire) {
            std::hint::spin_loop();
        }
        // SAFETY: `taken` was false, and is true until this is done.
        let out = f(unsafe { &mut *self.lists.get() });
        self.taken.store(false, Ordering::Release);
        out
    }

    /// Put a full list in. Its blocks are free and nobody else's.
    unsafe fn put(&self, list: List) {
        self.with(|lists| {
            (*list.first).next_list = *lists;
            *lists = list.first;
        });
    }

    /// A full list's first block, or null.
    unsafe fn take(&self) -> *mut Free {
        self.with(|lists| {
            let first = *lists;
            if !first.is_null() {
                *lists = (*first).next_list;
            }
            first
        })
    }
}

/// A full list of new blocks from the heap; empty when it has no more.
unsafe fn cut(bytes: usize) -> List {
    let len = full(bytes);
    let whole = System.alloc(Layout::from_size_align_unchecked(bytes * len, GRAIN));
    if whole.is_null() {
        return EMPTY;
    }
    let mut first = null_mut();
    for i in (0..len).rev() {
        let block = whole.add(i * bytes).cast::<Free>();
        (*block).next = first;
        first = block;
    }
    List { first, len }
}

/// See the module's doc.
pub struct Stocked;

// SAFETY: a block is in one list or one caller's hands, never both, and is as
// large and as aligned as asked (`size_for`), which is worked out from the
// layout alone, so freeing finds the size it was given out as. What isn't
// kept is the heap's own business.
unsafe impl GlobalAlloc for Stocked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some((size, bytes)) = size_for(layout) else {
            return System.alloc(layout);
        };
        STOCKS.with(|stocks| {
            let stock = &mut (*stocks.get())[size];
            if stock.now.len == 0 {
                std::mem::swap(&mut stock.now, &mut stock.spare);
            }
            if stock.now.len == 0 {
                let first = STORES[size].take();
                stock.now = if first.is_null() {
                    cut(bytes)
                } else {
                    let len = full(bytes);
                    List { first, len }
                };
            }
            let block = stock.now.first;
            if !block.is_null() {
                stock.now.first = (*block).next;
                stock.now.len -= 1;
            }
            block.cast()
        })
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let Some((size, bytes)) = size_for(layout) else {
            return System.dealloc(ptr, layout);
        };
        STOCKS.with(|stocks| {
            let stock = &mut (*stocks.get())[size];
            if stock.now.len == full(bytes) {
                if stock.spare.len > 0 {
                    STORES[size].put(stock.spare);
                }
                stock.spare = std::mem::replace(&mut stock.now, EMPTY);
            }
            let block = ptr.cast::<Free>();
            (*block).next = stock.now.first;
            stock.now.first = block;
            stock.now.len += 1;
        });
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if size_for(layout).is_none() {
            return System.alloc_zeroed(layout);
        }
        let ptr = self.alloc(layout);
        if !ptr.is_null() {
            ptr.write_bytes(0, layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(new_size, layout.align());
        match (size_for(layout), size_for(new)) {
            (None, None) => return System.realloc(ptr, layout, new_size),
            (Some(had), Some(wanted)) if had == wanted => return ptr,
            _ => {}
        }
        let moved = self.alloc(new);
        if !moved.is_null() {
            ptr.copy_to_nonoverlapping(moved, layout.size().min(new_size));
            self.dealloc(ptr, layout);
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_fits_and_few_are_wasteful() {
        let mut before = (0, GRAIN);
        for size in 1..=LARGEST {
            let layout = Layout::from_size_align(size, 8).unwrap();
            let (number, bytes) = size_for(layout).unwrap();
            assert!(bytes >= size && bytes % GRAIN == 0 && number < SIZES);
            assert!(
                size <= 256 || bytes * 4 <= size * 5 + 4,
                "{size} in {bytes}"
            );
            // One number has one size.
            assert_eq!(number == before.0, bytes == before.1);
            before = (number, bytes);
        }
        assert_eq!(before, (SIZES - 1, LARGEST));
        assert!(size_for(Layout::from_size_align(LARGEST + 1, 8).unwrap()).is_none());
        assert!(size_for(Layout::from_size_align(8, 64).unwrap()).is_none());
    }

    /// Blocks taken on one thread, grown and freed on another, while each is
    /// full of its own number: none is ever two holders'.
    #[test]
    fn blocks_are_nobody_elses() {
        struct Block(*mut u8, Layout, u8);
        unsafe impl Send for Block {}
        let check = |b: &Block| {
            let held = unsafe { std::slice::from_raw_parts(b.0, b.1.size()) };
            assert!(held.iter().all(|&x| x == b.2));
        };
        std::thread::scope(|scope| {
            for t in 0..4u64 {
                let (send, get) = std::sync::mpsc::channel::<Block>();
                scope.spawn(move || {
                    let mut seed = t + 1;
                    for i in 0..30_000 {
                        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                        // Mostly small, some past the largest kept.
                        let size = 1 + (seed >> 33) as usize % (16 << ((seed >> 20) % 13));
                        let layout = Layout::from_size_align(size, 8).unwrap();
                        let mark = i as u8 ^ t as u8;
                        let ptr = unsafe { Stocked.alloc(layout) };
                        assert_eq!(ptr as usize % 8, 0);
                        unsafe { ptr.write_bytes(mark, size) };
                        send.send(Block(ptr, layout, mark)).unwrap();
                    }
                });
                scope.spawn(move || {
                    for (i, mut b) in get.into_iter().enumerate() {
                        check(&b);
                        if i % 3 == 0 {
                            let size = b.1.size() * 2;
                            b.0 = unsafe { Stocked.realloc(b.0, b.1, size) };
                            check(&b);
                            b.1 = Layout::from_size_align(size, 8).unwrap();
                        }
                        unsafe { Stocked.dealloc(b.0, b.1) };
                    }
                });
            }
        });
    }
}
