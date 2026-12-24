// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::cell::RefCell;

// One synchronous, non-reentrant request at a time. Rust owns all allocations.
// The host only writes to the slice returned by prepare, then copies the
// response before calling prepare again.
thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[link(wasm_import_module = "gecko")]
unsafe extern "C" {
    fn regex(pattern: *const u8, len: usize, uri: *const u8, uri_len: usize) -> bool;
}

fn matches(pattern: &str, uri: &str) -> bool {
    // SAFETY: The host reads these valid UTF-8 slices synchronously and
    // retains neither pointer. Use Gecko's RegExp for JS-only syntax.
    unsafe { regex(pattern.as_ptr(), pattern.len(), uri.as_ptr(), uri.len()) }
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|buf| {
        buf.resize(len, 0);
        buf.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn execute() -> usize {
    BUFFER.with_borrow_mut(|buf| {
        *buf = super::dispatch(buf, matches);
        buf.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    BUFFER.with_borrow(|buf| buf.as_ptr())
}
