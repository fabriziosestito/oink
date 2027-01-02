//! An allocator that counts, so a script cannot fill the memory of a device.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
}

/// The system allocator with a count of the bytes that each thread holds. A
/// player sets it as its `#[global_allocator]`. Without it, a script is limited
/// only in the size of each value.
pub struct Counted;

/// The bytes that this thread holds now. Only a difference has a meaning.
pub(crate) fn live() -> isize {
    LIVE.try_with(Cell::get).unwrap_or(0)
}

fn count(bytes: usize, sign: isize) {
    let bytes = isize::try_from(bytes).unwrap_or(isize::MAX);
    let _ = LIVE.try_with(|live| live.set(live.get().wrapping_add(sign * bytes)));
}

// SAFETY: every call goes to the system allocator with the same arguments, and
// the counter allocates nothing.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size(), 1);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size(), 1);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        count(layout.size(), -1);
        System.dealloc(block, layout);
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size, 1);
        count(layout.size(), -1);
        System.realloc(block, layout, size)
    }
}
