// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let wasm;

function read(ptr, length) {
  return decoder.decode(new Uint8Array(wasm.memory.buffer, ptr, length));
}

// Keep ECMAScript regex syntax for existing profiles, including lookarounds.
function regex(pattern, length, uri, uriLength) {
  try {
    return new RegExp(read(pattern, length), "i").test(read(uri, uriLength));
  } catch {
    return false;
  }
}

function load() {
  const { binary } = ChromeUtils.importESModule(
    "resource:///modules/ZenRustBinary.sys.mjs",
  );
  const data = Uint8Array.from(atob(binary), (c) => c.charCodeAt(0));
  return new WebAssembly.Instance(new WebAssembly.Module(data), {
    gecko: { regex },
  }).exports;
}

/**
 * Calls into the shared Rust module. Copy the response before another call
 * can reuse the buffer. Either operation can grow WebAssembly memory.
 */
export function zenRust(op, args = {}) {
  wasm ??= load();
  // Gecko strings may have unmatched UTF-16 surrogates. Normalize them at
  // the boundary so every request is valid UTF-8 for Rust.
  const input = encoder.encode(
    JSON.stringify({ ...args, op }, (_, value) =>
      typeof value === "string" ? value.toWellFormed() : value,
    ),
  );
  const ptr = wasm.prepare(input.length);
  new Uint8Array(wasm.memory.buffer, ptr, input.length).set(input);
  const length = wasm.execute();
  const result = JSON.parse(read(wasm.output(), length));
  if (result.error) {
    throw new Error(result.error);
  }
  return result.value;
}
