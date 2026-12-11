use regex::bytes::{CaptureLocations, Regex};
use regex_automata::{
    Anchored, Input, Match, MatchKind, PatternID,
    nfa::thompson::{
        self,
        pikevm::{Cache, PikeVM},
    },
    util::{captures::Captures, syntax},
};
use regex_syntax::hir::{Hir, HirKind};
use std::{io, ops::Range};

struct Longest {
    vm: PikeVM,
    cache: Cache,
    captures: Captures,
}

enum Groups {
    First(CaptureLocations),
    Longest(Box<Longest>),
}

/// Find byte spans and capture groups using POSIX leftmost-longest matching.
pub struct CapturingRegex {
    first: Regex,
    groups: Groups,
}

fn empty_alternatives_last(expr: Hir) -> Hir {
    match expr.into_kind() {
        HirKind::Alternation(branches) => {
            let mut branches: Vec<_> = branches.into_iter().map(empty_alternatives_last).collect();
            branches.sort_by_key(|branch| matches!(branch.kind(), HirKind::Empty));
            Hir::alternation(branches)
        }
        HirKind::Concat(parts) => {
            Hir::concat(parts.into_iter().map(empty_alternatives_last).collect())
        }
        HirKind::Capture(mut group) => {
            group.sub = Box::new(empty_alternatives_last(*group.sub));
            Hir::capture(group)
        }
        HirKind::Repetition(mut rep) => {
            rep.sub = Box::new(empty_alternatives_last(*rep.sub));
            Hir::repetition(rep)
        }
        HirKind::Class(class) => Hir::class(class),
        HirKind::Look(look) => Hir::look(look),
        HirKind::Literal(literal) => Hir::literal(literal.0),
        HirKind::Empty => Hir::empty(),
    }
}

impl CapturingRegex {
    /// Compile a byte expression with leftmost-longest substitution and prefix captures.
    ///
    /// # Errors
    /// Returns an error if the expression is malformed or cannot be compiled.
    pub fn compile(pattern: &str, extended: bool, insensitive: bool) -> io::Result<Self> {
        Self::with_groups(
            crate::multiline(pattern, extended, insensitive)?,
            insensitive,
        )
    }

    /// Compile sed substitution captures with sed's bracket byte escapes.
    ///
    /// # Errors
    /// Returns an error when the sed pattern cannot be translated or compiled.
    pub fn compile_sed(pattern: &str, extended: bool, insensitive: bool) -> io::Result<Self> {
        Self::with_groups(
            crate::sed_multiline(pattern, extended, insensitive)?,
            insensitive,
        )
    }

    fn with_groups(first: Regex, insensitive: bool) -> io::Result<Self> {
        let groups = if first.as_str().contains('|') {
            let config = syntax::Config::new()
                .unicode(false)
                .utf8(false)
                .case_insensitive(insensitive)
                .dot_matches_new_line(true);
            let expression =
                syntax::parse_with(first.as_str(), &config).map_err(io::Error::other)?;
            let nfa = thompson::NFA::compiler()
                .configure(thompson::Config::new().utf8(false))
                .build_from_hir(&empty_alternatives_last(expression))
                .map_err(io::Error::other)?;
            let vm = PikeVM::builder()
                .configure(PikeVM::config().match_kind(MatchKind::All))
                .build_from_nfa(nfa)
                .map_err(io::Error::other)?;
            Groups::Longest(Box::new(Longest {
                cache: vm.create_cache(),
                captures: vm.create_captures(),
                vm,
            }))
        } else {
            Groups::First(first.capture_locations())
        };
        Ok(Self { first, groups })
    }

    /// Search on or after the given byte offset.
    pub fn find_at(&mut self, text: &[u8], start: usize) -> Option<Match> {
        self.search(text, start, false)
    }

    /// Search only at byte zero.
    pub fn prefix(&mut self, text: &[u8]) -> Option<Range<usize>> {
        self.search(text, 0, true).map(|m| m.range())
    }

    fn search(&mut self, text: &[u8], start: usize, anchored: bool) -> Option<Match> {
        if start > text.len() {
            return None;
        }
        match &mut self.groups {
            Groups::First(locations) => {
                let found = self.first.captures_read_at(locations, text, start)?;
                if anchored && found.start() != start {
                    return None;
                }
                Some(Match::new(PatternID::ZERO, found.range()))
            }
            Groups::Longest(longest) => {
                let first = if anchored {
                    start
                } else {
                    self.first.find_at(text, start)?.start()
                };
                let input = Input::new(text)
                    .span(first..text.len())
                    .anchored(Anchored::Yes);
                longest
                    .vm
                    .captures(&mut longest.cache, input, &mut longest.captures);
                longest.captures.get_match()
            }
        }
    }

    /// Return the number of capture slots, including the complete match at index zero.
    #[must_use]
    pub fn captures_len(&self) -> usize {
        self.first.captures_len()
    }

    /// Return whether the pattern declares a capturing group.
    #[must_use]
    pub fn has_groups(&self) -> bool {
        self.captures_len() > 1
    }

    /// Read a group immediately after a successful search. Group zero is the whole match.
    #[must_use]
    pub fn group(&self, index: usize) -> Option<Range<usize>> {
        match &self.groups {
            Groups::First(locations) => locations.get(index).map(|(start, end)| start..end),
            Groups::Longest(longest) => longest.captures.get_group(index).map(|s| s.range()),
        }
    }
}
