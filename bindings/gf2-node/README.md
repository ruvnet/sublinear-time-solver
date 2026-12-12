# Exact binary equations in Node

This optional adapter exposes the same packed GF(2) solver through WASM
and a Linux native addon. The Rust library has no Node dependency. No
artifacts, postinstall steps or package releases are needed.

Use Rust 1.91.1 and Node 24 to reproduce the test environment. Run from
the repository root.

```sh
cargo test --locked --lib
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.121 --locked
bash bindings/gf2-node/build.sh both
node bindings/gf2-node/benchmark.cjs wasm node > benchmark.json
```

Pass `wasm` or `node` alone to each script to select one runtime. The
native build requires Linux, a C linker and Node with NAPI 6. The WASM
build uses the root Cargo wasm feature and the matching wasm-bindgen CLI.
Keep the generated JS file, package.json and WASM binary together.

```js
const { solveGf2 } = require('./target/gf2-bridge/sublinear_solver.js');
// Or require('./target/gf2-bridge/gf2.node') on Linux.
// x0 XOR x1 = 1, x1 = 0
const answer = solveGf2(2, Uint32Array.of(3, 0, 2, 0), Uint8Array.of(1, 0));
const consistent = answer[0] === 1;
const rank = Buffer.from(answer).readUInt32LE(1);
console.log(consistent, rank, answer.slice(5)); // true, 2, [1, 0]
```

Supply a nonnegative integer column count as a JS number, a row major Uint32Array
of coefficients and one Uint8Array bit per equation. Rows are zero padded
to 64 bits, with the least significant bit of the first u32 denoting column
zero. Each row therefore consumes 2 times ceil(columns / 64) values.
The binding limits each dimension and input array to 16,777,216 elements.
Both bindings reject nonnumeric, nonfinite, fractional and out of range
widths before integer conversion.
Run large synchronous calls on a worker thread.

The result is a Uint8Array with a status byte, a four byte little endian
coefficient rank and unpacked evidence. Status 1 gives the solution bits in
column order. Status 0 gives a selector in original row order. XORing the
selected equations must yield zero on the left and one on the right. Both
paths verify against the original input before returning. Malformed shapes,
invalid padding and nonbinary RHS values throw errors.

## Benchmark protocol

The script tests 48 deterministic fixtures including zero width and word
boundaries, both dense and banded, with consistent and contradictory cases.
The dense timing cases have a rank floor to detect a degenerate generator.
A byte per coefficient JavaScript elimination baseline measures rank and
consistency. It unpacks the same transport format and does less work on
output since it returns no witness. This is a reference implementation.
No claim of comparison to optimized binary linear algebra libraries follows.

Each of the eight larger cases rotates runtime order, warms up three times,
then records 15 elapsed times in milliseconds. Module load is reported
separately. Timings include conversion, elimination and the Rust solver's
internal verification. They exclude fixture generation, startup, build and
the second independent JS verification. The JSON records raw samples and
medians. Use multiple seeds and independent process runs before selecting
a production backend. This is polynomial time elimination for dense storage.
