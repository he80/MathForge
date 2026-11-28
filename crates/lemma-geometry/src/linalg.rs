//! Small dense linear algebra for sketch-sized systems (tens to a few hundred unknowns).

/// Solves `a · x = b` by Gaussian elimination with partial pivoting. `None` if singular.
#[allow(clippy::needless_range_loop)]
pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        let pivot_row = a[col].clone();
        for row in col + 1..n {
            let f = a[row][col] / pivot_row[col];
            if f != 0.0 {
                for k in col..n {
                    a[row][k] -= f * pivot_row[k];
                }
                b[row] -= f * b[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let s: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// For each row in order, whether it is linearly independent of the rows before it
/// (modified Gram–Schmidt with re-orthogonalization). The count of `true` is the rank.
pub(crate) fn independent_rows(rows: &[Vec<f64>], rel_tol: f64) -> Vec<bool> {
    let mut basis: Vec<Vec<f64>> = Vec::new();
    rows.iter()
        .map(|r| {
            let rnorm = dot(r, r).sqrt();
            if rnorm == 0.0 {
                return false;
            }
            let mut v = r.clone();
            for _ in 0..2 {
                for b in &basis {
                    let d = dot(&v, b);
                    for (vi, bi) in v.iter_mut().zip(b) {
                        *vi -= d * bi;
                    }
                }
            }
            let norm = dot(&v, &v).sqrt();
            if norm > rel_tol * rnorm {
                basis.push(v.iter().map(|x| x / norm).collect());
                true
            } else {
                false
            }
        })
        .collect()
}

/// Which columns (unknowns) are fully determined by the rows: column `c` is determined when
/// every null-space vector of the matrix is zero at `c`. Uses reduced row-echelon form.
#[allow(clippy::needless_range_loop)]
pub(crate) fn determined_columns(m: &[Vec<f64>], n: usize, tol: f64) -> Vec<bool> {
    let mut a = m.to_vec();
    let rows = a.len();
    let mut pivot_of_col: Vec<Option<usize>> = vec![None; n];
    let mut r = 0;
    for c in 0..n {
        if r == rows {
            break;
        }
        let Some(p) = (r..rows).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs())) else {
            break;
        };
        if a[p][c].abs() <= tol {
            continue;
        }
        a.swap(r, p);
        let pv = a[r][c];
        for k in 0..n {
            a[r][k] /= pv;
        }
        let pivot_row = a[r].clone();
        for i in 0..rows {
            if i != r && a[i][c] != 0.0 {
                let f = a[i][c];
                for k in 0..n {
                    a[i][k] -= f * pivot_row[k];
                }
            }
        }
        pivot_of_col[c] = Some(r);
        r += 1;
    }
    let free: Vec<usize> = (0..n).filter(|&c| pivot_of_col[c].is_none()).collect();
    (0..n)
        .map(|c| match pivot_of_col[c] {
            None => false,
            Some(row) => free.iter().all(|&f| a[row][f].abs() <= tol),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_and_detects_singular() {
        let x = solve(vec![vec![2.0, 1.0], vec![1.0, 3.0]], vec![3.0, 5.0]).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
        assert!(solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
    }

    #[test]
    fn rank_and_determined_columns() {
        let rows = vec![
            vec![1.0, 0.0, 0.0],
            vec![0.0, 1.0, 1.0],
            vec![0.0, 2.0, 2.0],
        ];
        assert_eq!(independent_rows(&rows, 1e-9), vec![true, true, false]);
        // x0 fixed; x1 + x2 fixed only as a sum → neither x1 nor x2 is determined.
        assert_eq!(
            determined_columns(&rows, 3, 1e-12),
            vec![true, false, false]
        );
    }
}
