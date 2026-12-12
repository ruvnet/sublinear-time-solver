// Exact binary systems. Deterministic full rank, singular and inconsistent fixtures.
const assert = require('node:assert/strict');
const { performance } = require('node:perf_hooks');
const os = require('node:os');
const seed = 0x43a21025;
const runtimes = {};
const loadMs = {};
for (const name of process.argv.slice(2)) {
  assert.ok(['wasm', 'node'].includes(name));
  const t = performance.now();
  runtimes[name] = (name === 'wasm' ? require('../../target/gf2-bridge/sublinear_solver.js')
    : require('../../target/gf2-bridge/gf2.node')).solveGf2;
  loadMs[name] = performance.now() - t;
}
assert.ok(Object.keys(runtimes).length, 'Specify wasm, node or both');
const stride = n => 2 * Math.ceil(n / 64);

function fixture(n, fail, band) {
  const w = stride(n);
  const words = new Uint32Array((n + 1) * w);
  const rhs = new Uint8Array(n + 1);
  let state = seed;
  function random() {
    // Nonlinear mixing matters. A bare 32 bit XOR recurrence can cap rank at 32.
    state = (state + 0x6d2b79f5) >>> 0;
    let z = Math.imul(state ^ (state >>> 15), state | 1);
    z ^= z + Math.imul(z ^ (z >>> 7), z | 61);
    return (z ^ (z >>> 14)) >>> 0;
  }
  // Generate a dense or banded system with a known assignment.
  for (let i = 0; i < n; i++) {
    for (let j = 0; j < n; j++) {
      if (band && Math.abs(i-j) > 3) continue;
      if (random() & 1) {
        words[i*w+(j>>>5)] |= 1 << (j & 31);
        rhs[i] ^= j & 1;
      }
    }
  }
  words.set(words.subarray(0, w), n*w);
  rhs[n] = rhs[0] ^ Number(fail);
  return [n, words, rhs];
}

// Independent reference, explicitly unpacking to byte coefficients.
function scalar(n, words, rhs) {
  const rows = Array.from(rhs, (b,i) => {
    const row = new Uint8Array(n + 1);
    for (let j=0; j<n; j++) row[j] = (words[i*stride(n)+(j>>>5)] >>> (j&31)) & 1;
    row[n] = b;
    return row;
  });
  let rank = 0;
  for (let j=0; j<n; j++) {
    let p = rank;
    while (p<rows.length && !rows[p][j]) p++;
    if (p===rows.length) continue;
    [rows[p], rows[rank]] = [rows[rank],rows[p]];
    const pivot = rows[rank++];
    for (let i=rank; i<rows.length; i++) {
      const r = rows[i];
      if (r[j]) for (let k=j; k<=n; k++) r[k] ^= pivot[k];
    }
  }
  return [Number(!rows.slice(rank).some(row => row[n])), rank];
}

function verify([n, words, rhs], result, reference) {
  const [tag, rank] = reference;
  assert.equal(result[0], tag);
  assert.equal(Buffer.from(result).readUInt32LE(1), rank);
  const bits = result.subarray(5);
  assert.equal(bits.length, tag ? n : rhs.length);
  assert.ok(bits.every(bit => bit===0 || bit===1));
  const w = stride(n);
  if (tag) {
    for (let i=0; i<rhs.length; i++) {
      let sum = 0;
      for (let j=0; j<n; j++) sum ^= bits[j] & (words[i*w+(j>>>5)] >>> (j & 31));
      assert.equal(sum, rhs[i]);
    }
  } else {
    const sum = new Uint32Array(w);
    let parity=0;
    for (let i=0; i<bits.length; i++) if (bits[i]) {
      for (let j=0; j<w; j++) sum[j] ^= words[i*w+j];
      parity ^= rhs[i];
    }
    assert.ok(sum.every(v => v===0));
    assert.equal(parity, 1);
  }
}

for (const fn of Object.values(runtimes)) {
  // Empty rows are shape valid at every width. Only the dimension check can reject these.
  for (const width of [NaN, Infinity, -Infinity, -1, 4.5, 2**24+1, 2**32+4, '4', null, undefined]) {
    assert.throws(() => fn(width, new Uint32Array(), new Uint8Array()), String(width));
  }
  assert.throws(() => fn(2, Uint32Array.of(8,0), Uint8Array.of(0)));
  assert.throws(() => fn(2, Uint32Array.of(1), Uint8Array.of(0)));
  assert.throws(() => fn(2, Uint32Array.of(1,0), Uint8Array.of(3)));
}
const rows = [];
const reps = 15;
for (const n of [0,1,31,32,63,64,65,127,128,129,256,512]) {
  for (const fail of [false, true]) for (const band of [false,true]) {
    const args = fixture(n, fail, band);
    const ref = scalar(...args);
    assert.equal(ref[0], Number(!fail));
    const methods = Object.entries({scalar, ...runtimes});
    for (const fn of Object.values(runtimes)) verify(args, fn(...args), ref);
    if (n < 256) continue;
    if (!band) assert.ok(ref[1] >= n - 5, 'degenerate dense benchmark');
    const samples = Object.fromEntries(methods.map(([name]) => [name, []]));
    for (let k=0; k<reps+3; k++) {
      methods.push(methods.shift());
      for (const [name, fn] of methods) {
        const start = performance.now();
        const answer = fn(...args);
        const elapsed = performance.now() - start;
        if (name==='scalar') assert.deepEqual(answer,ref);
        else verify(args, answer, ref);
        if (k>=3) samples[name].push(elapsed);
      }
    }
    const medianMs = Object.fromEntries(Object.entries(samples)
      .map(([name, values]) => [name, [...values].sort((a,b)=>a-b)[7]]));
    rows.push({n, fail, band, rank: ref[1], medianMs, samples});
  }
}
console.log(JSON.stringify({seed, reps, loadMs, node:process.version, platform:process.platform,
  arch:process.arch, cpu:os.cpus()[0].model, rows}, null, 2));
