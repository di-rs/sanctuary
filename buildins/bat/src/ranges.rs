use std::str::FromStr;

#[derive(Clone)]
pub struct Range {
    start: i64,
    end: i64,
    context: u64,
}

impl FromStr for Range {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (span, context) = text.split_once("::").unwrap_or((text, "0"));
        let context = context.parse().map_err(|_| "invalid range context")?;
        let (start, end) = span.split_once(':').unwrap_or((span, span));
        let parse = |s: &str, default| {
            if s.is_empty() {
                Ok(default)
            } else {
                s.parse::<i64>()
                    .ok()
                    .filter(|n| *n != 0)
                    .ok_or("expected a nonzero line number")
            }
        };
        Ok(Self {
            start: parse(start, 1)?,
            end: parse(end, i64::MAX)?,
            context,
        })
    }
}
impl Range {
    pub const fn needs_length(&self) -> bool {
        self.start < 0 || self.end < 0
    }

    pub fn contains(&self, line: u64, total: u64) -> bool {
        let start = u64::try_from(self.start).unwrap_or_else(|_| {
            total
                .saturating_add(1)
                .saturating_sub(self.start.unsigned_abs())
        });
        let end = u64::try_from(self.end)
            .unwrap_or_else(|_| total.saturating_sub(self.end.unsigned_abs()));
        (start.saturating_sub(self.context)..=end.saturating_add(self.context)).contains(&line)
    }
}
