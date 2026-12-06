//! Line differences (P6-TUF-63, coada #61 of the TUF lab), shared by `diferente` and, later, `git diff` (P6-TUF-62).
//! The shortest edit script of E. W. Myers ("An O(ND) Difference Algorithm and Its Variations", 1986), after the common
//! first and last lines are set aside; the unified format with 3 lines of context, written as the usual `diff -u` writes
//! its hunks. Included with `#[path]`. Our own code.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// One step of the edit script: a line kept (index in a, index in b), removed from a, or added from b.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Same(usize, usize),
    Del(usize),
    Add(usize),
}

/// The most differences searched for (the work and memory grow with its square); past it the middle is shown as all
/// removed, then all added.
pub const MAX_D: usize = 2000;

/// The edit script turning `a` into `b`, in order.
pub fn diff<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Op> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut ops: Vec<Op> = (0..pre).map(|i| Op::Same(i, i)).collect();
    match middle(ma, mb) {
        Some(mid) => ops.extend(mid.into_iter().map(|op| match op {
            Op::Same(x, y) => Op::Same(x + pre, y + pre),
            Op::Del(x) => Op::Del(x + pre),
            Op::Add(y) => Op::Add(y + pre),
        })),
        None => {
            ops.extend((0..ma.len()).map(|x| Op::Del(x + pre)));
            ops.extend((0..mb.len()).map(|y| Op::Add(y + pre)));
        }
    }
    ops.extend((0..suf).map(|i| Op::Same(a.len() - suf + i, b.len() - suf + i)));
    ops
}

/// Myers' greedy search, keeping each round's furthest points to walk back; None past MAX_D.
fn middle<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    let off = max as isize + 1;
    let mut v = alloc::vec![0isize; 2 * max + 3];
    // trace[d] = v for k in -(d+1)..=(d+1) as it was when round d started.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut end = None;
    'search: for d in 0..=max.min(MAX_D) as isize {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        let mut k = -d;
        while k <= d {
            let at = (off + k) as usize;
            let mut x = if k == -d || (k != d && v[at - 1] < v[at + 1]) { v[at + 1] } else { v[at - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at] = x;
            if x >= n && y >= m {
                end = Some(d);
                break 'search;
            }
            k += 2;
        }
    }
    let dmax = end?;
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=dmax).rev() {
        if d == 0 {
            while x > 0 && y > 0 {
                ops.push(Op::Same(x as usize - 1, y as usize - 1));
                x -= 1;
                y -= 1;
            }
            break;
        }
        let snap = &trace[d as usize];
        let get = |k: isize| snap[(k + d + 1) as usize];
        let k = x - y;
        let prev_k = if k == -d || (k != d && get(k - 1) < get(k + 1)) { k + 1 } else { k - 1 };
        let prev_x = get(prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Same(x as usize - 1, y as usize - 1));
            x -= 1;
            y -= 1;
        }
        if x == prev_x {
            ops.push(Op::Add(y as usize - 1));
        } else {
            ops.push(Op::Del(x as usize - 1));
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    Some(ops)
}

/// How many lines were removed and added.
pub fn counts(ops: &[Op]) -> (usize, usize) {
    ops.iter().fold((0, 0), |(d, a), op| match op {
        Op::Del(_) => (d + 1, a),
        Op::Add(_) => (d, a + 1),
        Op::Same(..) => (d, a),
    })
}

/// The ranges of `ops` that make up the hunks with `context` lines around each change (changes closer than twice the
/// context share a hunk).
pub fn hunks(ops: &[Op], context: usize) -> Vec<(usize, usize)> {
    let changes: Vec<usize> = (0..ops.len()).filter(|&i| !matches!(ops[i], Op::Same(..))).collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &c in &changes {
        let start = c.saturating_sub(context);
        let end = (c + 1 + context).min(ops.len());
        match out.last_mut() {
            Some(last) if start <= last.1 => last.1 = end,
            _ => out.push((start, end)),
        }
    }
    out
}

/// `start,len` as unified diffs write it: a single line without `,1`; an empty side starts at the line before.
fn range(first: Option<usize>, len: usize, before: usize) -> String {
    match (first, len) {
        (_, 0) => format!("{},0", before),
        (Some(f), 1) => format!("{}", f + 1),
        (Some(f), l) => format!("{},{}", f + 1, l),
        (None, l) => format!("{},{}", before, l),
    }
}

/// The unified diff of two texts split in lines (`---` / `+++` lines included); empty when they are the same.
pub fn unified(a: &[&str], b: &[&str], name_a: &str, name_b: &str, context: usize) -> String {
    let ops = diff(a, b);
    let mut out = String::new();
    let hs = hunks(&ops, context);
    if hs.is_empty() {
        return out;
    }
    out.push_str(&format!("--- {}\n+++ {}\n", name_a, name_b));
    for (s, e) in hs {
        let part = &ops[s..e];
        let first_a = part.iter().find_map(|op| match op {
            Op::Same(x, _) | Op::Del(x) => Some(*x),
            Op::Add(_) => None,
        });
        let first_b = part.iter().find_map(|op| match op {
            Op::Same(_, y) | Op::Add(y) => Some(*y),
            Op::Del(_) => None,
        });
        let len_a = part.iter().filter(|op| !matches!(op, Op::Add(_))).count();
        let len_b = part.iter().filter(|op| !matches!(op, Op::Del(_))).count();
        // The line before an empty side: how many lines of that side come before this hunk.
        let before_a = ops[..s].iter().filter(|op| !matches!(op, Op::Add(_))).count();
        let before_b = ops[..s].iter().filter(|op| !matches!(op, Op::Del(_))).count();
        out.push_str(&format!("@@ -{} +{} @@\n", range(first_a, len_a, before_a), range(first_b, len_b, before_b)));
        for op in part {
            match *op {
                Op::Same(x, _) => out.push_str(&format!(" {}\n", a[x])),
                Op::Del(x) => out.push_str(&format!("-{}\n", a[x])),
                Op::Add(y) => out.push_str(&format!("+{}\n", b[y])),
            }
        }
    }
    out
}
