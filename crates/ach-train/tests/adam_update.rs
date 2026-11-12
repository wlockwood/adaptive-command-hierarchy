use ach_train::gradient::Adam;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct CountingAllocator;

thread_local! {
    static COUNT_ALLOCATIONS: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

fn record_allocation() {
    if COUNT_ALLOCATIONS.try_with(Cell::get).unwrap_or(false) {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: Every operation forwards its original pointer/layout to System.
// The thread-local counters neither allocate nor change allocation behavior.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_allocation();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn adam_successful_updates_allocate_no_heap_memory() {
    let mut optimizer = Adam::new(4);
    let mut parameters = [0.3, -0.7, 1.0e-9, 10.0];
    let gradient = [3.0, -4.0, 1.0e-10, -2.0];
    ALLOCATIONS.with(|count| count.set(0));
    COUNT_ALLOCATIONS.with(|enabled| enabled.set(true));
    let result = (0..4).try_for_each(|_| optimizer.update(&mut parameters, &gradient, 0.03, 0.5));
    COUNT_ALLOCATIONS.with(|enabled| enabled.set(false));
    let allocations = ALLOCATIONS.with(Cell::get);
    result.unwrap();
    assert_eq!(optimizer.step(), 4);
    assert_eq!(allocations, 0, "successful Adam updates allocated");
}

#[test]
fn adam_matches_frozen_f64_arithmetic_across_clipping_and_resume() {
    let mut optimizer: Adam = serde_json::from_value(serde_json::json!({
        "first_moment": [0.2, -0.3, 0.0, 0.01],
        "second_moment": [0.04, 0.09, 1.0e-20, 0.2],
        "step": 7
    }))
    .unwrap();
    let mut parameters = [0.3, -0.7, 1.0e-9, 10.0];
    // Frozen f32 bit patterns from the original f64 update, with rounding only
    // when each full moment/parameter result is stored. Cover clipped, unclipped,
    // and zero gradients, including a small second moment sensitive to rounding.
    for (gradient, rate, cap, expected_parameters, expected_first, expected_second) in [
        (
            [3.0, -4.0, 1.0e-10, -2.0],
            0.03,
            0.5,
            [0x3e97193e, 0xbf31f7b9, 0xb6938d08, 0x4120006a],
            [0x3e54d7c2, 0xbe9d4155, 0x2b82abe6, 0xbc1cc989],
            [0x3d23fe73, 0x3db86b0d, 0x1e3cb517, 0x3e4ca169],
        ),
        (
            [-0.2, 0.4, -1.0e-10, 0.6],
            0.002,
            10.0,
            [0x3e96f76a, 0xbf31e7c5, 0xb5e2f678, 0x41200045],
            [0x3e2b141a, 0xbe721970, 0xad2138a9, 0x3d527b9e],
            [0x3d23fe69, 0x3db88fba, 0x1e3cb523, 0x3e4ccb66],
        ),
        (
            [0.0; 4],
            0.01,
            1.0,
            [0x3e966074, 0xbf31a093, 0x3724bfef, 0x411fff9f],
            [0x3e19f87e, 0xbe59e3b2, 0xad111965, 0x3d3d6f41],
            [0x3d23d46e, 0x3db8607b, 0x1e3c84d4, 0x3e4c96f9],
        ),
    ] {
        optimizer
            .update(&mut parameters, &gradient, rate, cap)
            .unwrap();
        assert_eq!(parameters.map(f32::to_bits), expected_parameters);
        let state = serde_json::to_value(&optimizer).unwrap();
        for (field, expected) in [
            ("first_moment", expected_first),
            ("second_moment", expected_second),
        ] {
            let actual: Vec<_> = state[field]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| (v.as_f64().unwrap() as f32).to_bits())
                .collect();
            assert_eq!(actual, expected);
        }
        assert_eq!(state.as_object().unwrap().len(), 3);
        optimizer = serde_json::from_slice(&serde_json::to_vec(&optimizer).unwrap()).unwrap();
    }
    assert_eq!(optimizer.step(), 10);
}

fn assert_rejected_unchanged(
    mut optimizer: Adam,
    mut parameters: [f32; 2],
    gradient: &[f32],
    rate: f32,
    cap: f32,
) {
    let before_optimizer = optimizer.clone();
    let before_parameters = parameters.map(f32::to_bits);
    assert!(
        optimizer
            .update(&mut parameters, gradient, rate, cap)
            .is_err()
    );
    assert_eq!(optimizer, before_optimizer);
    assert_eq!(parameters.map(f32::to_bits), before_parameters);
}

#[test]
fn adam_rejects_malformed_inputs_and_state_without_mutation() {
    for (gradient, rate, cap) in [
        (vec![1.0], 0.1, 1.0),
        (vec![1.0, f32::NAN], 0.1, 1.0),
        (vec![1.0, 2.0], f32::INFINITY, 1.0),
        (vec![1.0, 2.0], 0.0, 1.0),
        (vec![1.0, 2.0], 0.1, -1.0),
    ] {
        assert_rejected_unchanged(Adam::new(2), [1.0, 2.0], &gradient, rate, cap);
    }
    assert_rejected_unchanged(Adam::new(2), [1.0, f32::NAN], &[1.0, 2.0], 0.1, 1.0);
    for state in [
        serde_json::json!({"first_moment": [0.0], "second_moment": [0.0, 0.0], "step": 0}),
        serde_json::json!({"first_moment": [0.0, 0.0], "second_moment": [0.0], "step": 0}),
        serde_json::json!({"first_moment": [0.0, 0.0], "second_moment": [0.0, -1.0], "step": 0}),
        serde_json::json!({"first_moment": [0.0, 0.0], "second_moment": [0.0, 0.0], "step": u64::MAX}),
    ] {
        assert_rejected_unchanged(
            serde_json::from_value(state).unwrap(),
            [1.0, 2.0],
            &[0.1, 0.0],
            0.1,
            1.0,
        );
    }
}

#[test]
fn adam_late_overflow_keeps_earlier_parameters_and_moments_unchanged() {
    // Element zero would commit a valid update; element one overflows variance.
    assert_rejected_unchanged(Adam::new(2), [1.0, 2.0], &[1.0, f32::MAX], 0.1, f32::MAX);
    // Finite moments but the final parameter subtraction is outside f32 range.
    assert_rejected_unchanged(Adam::new(2), [0.0, -f32::MAX], &[0.0, 1.0], f32::MAX, 1.0);
}
