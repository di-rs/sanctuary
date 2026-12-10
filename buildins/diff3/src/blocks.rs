use cli_diff::{Change, compare};
use std::ops::Range;

pub struct Block {
    pub mine: Range<usize>,
    pub base: Range<usize>,
    pub yours: Range<usize>,
}

struct Edit {
    base: Range<usize>,
    count: usize,
    mine: bool,
}

fn edits(base: &[&[u8]], side: &[&[u8]], mine: bool) -> Vec<Edit> {
    let lines = compare(base, side, <[u8]>::eq);
    let mut changes = Vec::new();
    for run in lines.chunk_by(|a, b| (a.change == Change::Same) == (b.change == Change::Same)) {
        let Some(first) = run.first().filter(|f| f.change != Change::Same) else {
            continue;
        };
        let old = run.iter().filter(|l| l.change == Change::Remove).count();
        let count = run.iter().filter(|l| l.change == Change::Add).count();
        changes.push(Edit {
            base: first.old..first.old.saturating_add(old),
            count,
            mine,
        });
    }
    changes
}

pub fn blocks(mine: &[&[u8]], base: &[&[u8]], yours: &[&[u8]]) -> Vec<Block> {
    let mut edits = edits(base, mine, true)
        .into_iter()
        .chain(edits(base, yours, false))
        .collect::<Vec<_>>();
    edits.sort_by_key(|e| e.base.start);
    let mut pending = edits.iter().peekable();
    let mut result = Vec::new();
    let mut cursor = (0usize, 0usize, 0usize);
    while let Some(first) = pending.peek() {
        let start = first.base.start;
        let mut end = first.base.end;
        let mut mine_change = (0usize, 0usize);
        let mut your_change = (0usize, 0usize);
        while let Some(edit) = pending.next_if(|e| e.base.start <= end) {
            end = end.max(edit.base.end);
            let change = if edit.mine {
                &mut mine_change
            } else {
                &mut your_change
            };
            change.0 = change.0.saturating_add(edit.base.len());
            change.1 = change.1.saturating_add(edit.count);
        }
        let gap = start.saturating_sub(cursor.1);
        let size = end.saturating_sub(start);
        let span = |pos: usize, change: (usize, usize)| {
            let begin = pos.saturating_add(gap);
            begin
                ..begin
                    .saturating_add(size.saturating_sub(change.0))
                    .saturating_add(change.1)
        };
        let mine = span(cursor.0, mine_change);
        let yours = span(cursor.2, your_change);
        cursor = (mine.end, end, yours.end);
        result.push(Block {
            mine,
            base: start..end,
            yours,
        });
    }
    result
}
