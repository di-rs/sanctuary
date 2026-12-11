#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Same,
    Remove,
    Add,
}

pub struct Line<'a> {
    pub change: Change,
    pub text: &'a [u8],
    pub old: usize,
    pub new: usize,
}

fn reach(row: &[usize], diagonal: isize) -> usize {
    let depth = row.len().saturating_sub(1);
    let position = depth
        .checked_add_signed(diagonal)
        .map(|offset| offset.div_euclid(2));
    position
        .and_then(|index| row.get(index))
        .copied()
        .unwrap_or(0)
}

fn previous(row: &[usize], depth: isize, diagonal: isize) -> isize {
    let lower = diagonal.saturating_sub(1);
    let upper = diagonal.saturating_add(1);
    if diagonal == depth.saturating_neg()
        || (diagonal != depth && reach(row, lower) < reach(row, upper))
    {
        upper
    } else {
        lower
    }
}

fn backtrack(rows: &[Vec<usize>], mut x: usize, mut y: usize) -> Vec<Change> {
    let mut reversed = Vec::new();
    for (index, row) in rows.iter().enumerate().rev() {
        let depth = isize::try_from(index.saturating_add(1)).unwrap_or(isize::MAX);
        let diagonal = isize::try_from(x)
            .unwrap_or(isize::MAX)
            .saturating_sub(isize::try_from(y).unwrap_or(isize::MAX));
        let prev = previous(row, depth, diagonal);
        let target_x = reach(row, prev);
        let target_y = target_x.saturating_add_signed(prev.saturating_neg());
        while x > target_x && y > target_y {
            reversed.push(Change::Same);
            x = x.saturating_sub(1);
            y = y.saturating_sub(1);
        }
        if x == target_x {
            reversed.push(Change::Add);
            y = y.saturating_sub(1);
        } else {
            reversed.push(Change::Remove);
            x = x.saturating_sub(1);
        }
    }
    reversed.extend(std::iter::repeat_n(Change::Same, x.min(y)));
    reversed.reverse();
    reversed
}

fn middle(left: &[&[u8]], right: &[&[u8]], equal: &impl Fn(&[u8], &[u8]) -> bool) -> Vec<Change> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    if !left.is_empty() && !right.is_empty() {
        for depth in 0..=left.len().saturating_add(right.len()).min(1024) {
            let d = isize::try_from(depth).unwrap_or(isize::MAX);
            let mut row = Vec::with_capacity(depth.saturating_add(1));
            for k in (d.saturating_neg()..=d).step_by(2) {
                let mut x = rows.last().map_or(0, |last| {
                    let p = previous(last, d, k);
                    reach(last, p).saturating_add(usize::from(p < k))
                });
                let mut y = x.saturating_add_signed(k.saturating_neg());
                while left
                    .get(x)
                    .zip(right.get(y))
                    .is_some_and(|(a, b)| equal(a, b))
                {
                    x = x.saturating_add(1);
                    y = y.saturating_add(1);
                }
                row.push(x);
                if x >= left.len() && y >= right.len() {
                    return backtrack(&rows, left.len(), right.len());
                }
            }
            rows.push(row);
        }
    }
    std::iter::repeat_n(Change::Remove, left.len())
        .chain(std::iter::repeat_n(Change::Add, right.len()))
        .collect()
}

#[must_use]
pub fn compare<'a>(
    left: &[&'a [u8]],
    right: &[&'a [u8]],
    equal: impl Fn(&[u8], &[u8]) -> bool,
) -> Vec<Line<'a>> {
    let prefix = left
        .iter()
        .zip(right)
        .take_while(|(a, b)| equal(a, b))
        .count();
    let (_, after_l) = left.split_at(prefix);
    let (_, after_r) = right.split_at(prefix);
    let suffix = after_l
        .iter()
        .rev()
        .zip(after_r.iter().rev())
        .take_while(|(a, b)| equal(a, b))
        .count();
    let (core_l, _) = after_l.split_at(after_l.len().saturating_sub(suffix));
    let (core_r, _) = after_r.split_at(after_r.len().saturating_sub(suffix));
    let changes = std::iter::repeat_n(Change::Same, prefix)
        .chain(middle(core_l, core_r, &equal))
        .chain(std::iter::repeat_n(Change::Same, suffix));
    let mut old = 0_usize;
    let mut new = 0_usize;
    changes
        .map(|change| {
            let text = if change == Change::Add {
                right.get(new)
            } else {
                left.get(old)
            }
            .copied()
            .unwrap_or_default();
            let line = Line {
                change,
                text,
                old,
                new,
            };
            old = old.saturating_add(usize::from(change != Change::Add));
            new = new.saturating_add(usize::from(change != Change::Remove));
            line
        })
        .collect()
}
