//! Exact rectangular systems over GF(2). Each row has ceil(n/64) little
//! endian words. Column zero is the low bit. Unused high bits must be zero.
//!
//! Forward elimination stores its multipliers in the consumed bits of A.
//! On inconsistency a single reverse walk recovers a contradiction certificate,
//! avoiding an auxiliary m by m identity matrix and its row updates.
//!
//! ```
//! use sublinear_solver::gf2::{solve, Proof};
//! let report = solve(2, &[0b11, 0b10], &[1, 0]).unwrap();
//! assert_eq!(report.rank, 2);
//! assert_eq!(report.proof, Proof::Solution(vec![1, 0]));
//! ```

use alloc::{vec, vec::Vec};

/// Exact evidence. Entries are individual bits, one byte each.
#[derive(Debug, PartialEq, Eq)]
pub enum Proof {
    /// Assignment in original column order. Free variables are set to zero.
    Solution(Vec<u8>),
    /// Original row selector y with yᵀ A = 0 and yᵀ b = 1.
    Contradiction(Vec<u8>),
}

/// Rank of the coefficient matrix and a checkable answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    /// Number of independent coefficient rows, even for inconsistent systems.
    pub rank: usize,
    /// A witness or contradiction, verified against the input before returning.
    pub proof: Proof,
}

fn validate(n: usize, a: &[u64], b: &[u8]) -> Result<usize, &'static str> {
    if n > isize::MAX as usize {
        return Err("invalid width");
    }
    let w = n.div_ceil(64);
    if w.checked_mul(b.len()) != Some(a.len()) || b.iter().any(|&v| v > 1) {
        return Err("invalid shape or nonbinary RHS");
    }
    let tail = n % 64;
    if tail != 0 && a.chunks_exact(w).any(|row| row[w - 1] >> tail != 0) {
        return Err("nonzero row padding");
    }
    Ok(w)
}

fn dot(x: &[u64], y: &[u64]) -> u8 {
    (x.iter()
        .zip(y)
        .fold(0u64, |acc, (a, b)| acc ^ (a & b))
        .count_ones()
        & 1) as u8
}

fn xor(x: &mut [u64], y: &[u64]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a ^= b;
    }
}

impl Proof {
    /// Validate the decision independently of elimination. Rank is separate.
    pub fn verify(&self, n: usize, a: &[u64], b: &[u8]) -> bool {
        let Ok(w) = validate(n, a, b) else {
            return false;
        };
        match self {
            Self::Solution(bits) => {
                if bits.len() != n || bits.iter().any(|&v| v > 1) {
                    return false;
                }
                let mut x = vec![0; w];
                for (i, &bit) in bits.iter().enumerate() {
                    x[i / 64] |= u64::from(bit) << (i % 64);
                }
                b.iter()
                    .enumerate()
                    .all(|(i, &rhs)| dot(&a[i * w..(i + 1) * w], &x) == rhs)
            }
            Self::Contradiction(y) => {
                if y.len() != b.len() || y.iter().any(|&v| v > 1) {
                    return false;
                }
                if y.is_empty() {
                    return false;
                }
                let mut sum = vec![0; w];
                let mut rhs = 0;
                for (i, &take) in y.iter().enumerate() {
                    if take == 1 {
                        xor(&mut sum, &a[i * w..(i + 1) * w]);
                        rhs ^= b[i];
                    }
                }
                rhs == 1 && sum.iter().all(|&v| v == 0)
            }
        }
    }
}

/// Solve A x = b exactly. Time O(m n + m r ceil(n/64) + m + n), rank r.
/// Workspace O(m ceil(n/64) + m + n). No numerical fallback or tolerance.
/// Returns an error for malformed input or a failed certificate check.
pub fn solve(n: usize, a: &[u64], b: &[u8]) -> Result<Report, &'static str> {
    let w = validate(n, a, b)?;
    let mut matrix = a.to_vec();
    let mut rhs = b.to_vec();
    let mut order = (0..b.len()).collect::<Vec<_>>();
    let mut pivots = Vec::with_capacity(n.min(b.len()));
    for col in 0..n {
        let r = pivots.len();
        if r == b.len() {
            break;
        }
        let j = col / 64;
        let mask = 1u64 << (col % 64);
        let Some(p) = (r..b.len()).find(|&i| matrix[i * w + j] & mask != 0) else {
            continue;
        };
        if p != r {
            let (head, rest) = matrix.split_at_mut(p * w);
            head[r * w..(r + 1) * w].swap_with_slice(&mut rest[..w]);
            order.swap(p, r);
            rhs.swap(p, r);
        }
        let (_, rest) = matrix.split_at_mut(r * w);
        let (pivot, tail) = rest.split_at_mut(w);
        // Only touch columns strictly after col. Retain this pivot bit
        // as L[i,r] and earlier bits as their previous multipliers.
        let high = pivot[j] & !(mask | (mask - 1));
        let v = rhs[r];
        for (row, bit) in tail.chunks_exact_mut(w).zip(&mut rhs[r + 1..]) {
            if row[j] & mask != 0 {
                row[j] ^= high;
                xor(&mut row[j + 1..], &pivot[j + 1..]);
                *bit ^= v;
            }
        }
        pivots.push(col);
    }

    let rank = pivots.len();
    let proof = if let Some(i) = (rank..b.len()).find(|&i| rhs[i] == 1) {
        // A zero coefficient row has RHS one. Undo the triangular row
        // operations on its selector, accounting for all row permutations.
        let mut y = vec![0; b.len()];
        y[order[i]] = 1;
        let mut trace = matrix[i * w..(i + 1) * w].to_vec();
        for (k, &col) in pivots.iter().enumerate().rev() {
            let j = col / 64;
            if trace[j] & (1u64 << (col % 64)) != 0 {
                y[order[k]] = 1;
                xor(&mut trace[..=j], &matrix[k * w..=k * w + j]);
            }
        }
        Proof::Contradiction(y)
    } else {
        let mut bits = Vec::new();
        bits.try_reserve_exact(n)
            .map_err(|_| "solution too large")?;
        let mut x = vec![0; w];
        for (k, &col) in pivots.iter().enumerate().rev() {
            // Earlier variables are still zero so stored L bits are ignored.
            let j = col / 64;
            let val = rhs[k] ^ dot(&matrix[k * w + j..(k + 1) * w], &x[j..]);
            x[j] |= u64::from(val) << (col % 64);
        }
        bits.extend((0..n).map(|i| ((x[i / 64] >> (i % 64)) & 1) as u8));
        Proof::Solution(bits)
    };
    if !proof.verify(n, a, b) {
        return Err("certificate mismatch");
    }
    Ok(Report { rank, proof })
}

/// Typed array transport shared by WASM and Node. Each u64 is two u32s
/// (low, high). Output bytes: 1 for solution or 0 for contradiction, then
/// rank as four little endian bytes, then the unpacked proof bits.
pub fn solve_words(columns: f64, words: &[u32], rhs: &[u8]) -> Result<Vec<u8>, &'static str> {
    // Validate the original JS number. An integer ABI would silently wrap
    // 2^32+k to k and truncate fractional values before we could check them.
    if !columns.is_finite() || !(0.0..=16_777_216.0).contains(&columns) || columns % 1.0 != 0.0 {
        return Err("columns must be an integer in 0..=16777216");
    }
    let n = columns as usize;
    if rhs.len() > 16_777_216 || words.len() > 16_777_216 {
        return Err("input exceeds typed array limit");
    }
    if n.div_ceil(64)
        .checked_mul(2)
        .and_then(|s| s.checked_mul(rhs.len()))
        != Some(words.len())
    {
        return Err("invalid packed word count");
    }
    let rows = words
        .chunks_exact(2)
        .map(|p| u64::from(p[0]) | (u64::from(p[1]) << 32))
        .collect::<Vec<_>>();
    let report = solve(n, &rows, rhs)?;
    let (tag, bits) = match report.proof {
        Proof::Solution(x) => (1, x),
        Proof::Contradiction(y) => (0, y),
    };
    let mut out = Vec::with_capacity(bits.len() + 5);
    out.push(tag);
    out.extend_from_slice(&(report.rank as u32).to_le_bytes());
    out.extend(bits);
    Ok(out)
}

/// JavaScript entry point. See [solve_words] for the typed array format.
#[cfg(feature = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(js_name = solveGf2)]
pub fn solve_gf2(
    columns: wasm_bindgen::JsValue,
    words: &[u32],
    rhs: &[u8],
) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    let columns = columns
        .as_f64()
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("columns must be a number"))?;
    solve_words(columns, words, rhs).map_err(wasm_bindgen::JsValue::from_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustive_three_by_three() {
        for code in 0..4096usize {
            let rows: Vec<_> = (0..3).map(|i| ((code >> (i * 4)) & 7) as u64).collect();
            let b: Vec<_> = (0..3).map(|i| ((code >> (i * 4 + 3)) & 1) as u8).collect();
            let mut image = [false; 8];
            for x in 0..8u64 {
                let y = rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| (((row & x).count_ones() & 1) as usize) << i)
                    .sum::<usize>();
                image[y] = true;
            }
            let r = solve(3, &rows, &b).unwrap();
            let target = usize::from(b[0] + 2 * b[1] + 4 * b[2]);
            assert_eq!(image.iter().filter(|&&v| v).count(), 1 << r.rank);
            assert_eq!(image[target], matches!(r.proof, Proof::Solution(_)));
            assert!(r.proof.verify(3, &rows, &b));
        }
    }

    #[test]
    fn rectangular_swaps_and_multiple_words() {
        // x64, x63+x64, x0+x63+x64, x0+x63
        let rows = [0, 1, 1 << 63, 1, 1 + (1 << 63), 1, 1 + (1 << 63), 0];
        for rhs in [[1, 0, 1, 0], [1, 0, 1, 1]] {
            let r = solve(65, &rows, &rhs).unwrap();
            assert_eq!(r.rank, 3);
            assert_eq!(matches!(r.proof, Proof::Solution(_)), rhs[3] == 0);
            assert!(r.proof.verify(65, &rows, &rhs));
        }
        assert!(!Proof::Contradiction(vec![1; 4]).verify(65, &rows, &[0; 4]));
        assert!(!Proof::Solution(vec![0; 65]).verify(65, &rows, &[1; 4]));
    }

    #[test]
    fn empty_and_bad_inputs() {
        assert_eq!(
            solve(0, &[], &[1]).unwrap().proof,
            Proof::Contradiction(vec![1])
        );
        assert_eq!(
            solve(2, &[], &[]).unwrap().proof,
            Proof::Solution(vec![0, 0])
        );
        assert_eq!(solve(0, &[], &[]).unwrap().rank, 0);
        assert!(solve(64, &[0], &[2]).is_err());
        assert!(solve(65, &[0, 2], &[0]).is_err());
        assert!(solve(1, &[0], &[]).is_err());
        assert!(solve(usize::MAX, &[], &[]).is_err());
        assert!(solve_words(64.0, &[1], &[0]).is_err());
        for invalid in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            4.5,
            16_777_217.0,
            4_294_967_300.0,
        ] {
            assert!(solve_words(invalid, &[], &[]).is_err());
        }
        assert_eq!(
            solve_words(2.0, &[3, 0, 2, 0], &[1, 0]).unwrap(),
            [1, 2, 0, 0, 0, 1, 0]
        );
    }
}
