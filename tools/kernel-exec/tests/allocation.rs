//! The timed path, `Engine::run`, does not allocate. A separate test binary,
//! because it replaces the global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use kernel_exec_proto::{design, Engine, Lanes, Rng};

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every call is forwarded unchanged to `System`; the counter is a
// const-initialised thread local without a destructor, so touching it does
// not itself allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        System.realloc(ptr, layout, size)
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn a_run_does_not_allocate() {
    let design = design(64, 32, 42);
    for lanes in [Lanes::One, Lanes::SixtyFour] {
        let (mut engine, _) = Engine::interpreter(&design, lanes);
        let mut rng = Rng::new(7);
        let mut state = vec![0; engine.state().len()];
        // Value planes only, so every bit starts known.
        let values = state.len() / 2;
        for word in &mut state[values..] {
            *word = rng.next_u64();
        }
        engine.set_state(&state);

        let before = ALLOCATIONS.get();
        engine.run(10);
        assert_eq!(ALLOCATIONS.get() - before, 0, "{lanes:?}");
        assert!(engine.rounds > 10, "{lanes:?}: no update rounds ran");
    }
}
