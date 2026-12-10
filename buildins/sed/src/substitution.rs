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

pub struct Pattern {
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

impl Pattern {
    pub fn new(first: Regex, insensitive: bool) -> io::Result<Self> {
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

    pub fn find(&mut self, input: &Input<'_>) -> Option<Match> {
        let text = input.haystack();
        match &mut self.groups {
            Groups::First(locations) => {
                let found = self
                    .first
                    .captures_read_at(locations, text, input.start())?;
                Some(Match::new(PatternID::ZERO, found.range()))
            }
            Groups::Longest(longest) => {
                let first = self.first.find_at(text, input.start())?;
                let anchored = input
                    .clone()
                    .span(first.start()..input.end())
                    .anchored(Anchored::Yes);
                longest
                    .vm
                    .captures(&mut longest.cache, anchored, &mut longest.captures);
                longest.captures.get_match()
            }
        }
    }

    pub fn group(&self, index: usize) -> Option<Range<usize>> {
        match &self.groups {
            Groups::First(locations) => locations.get(index).map(|(start, end)| start..end),
            Groups::Longest(longest) => longest.captures.get_group(index).map(|s| s.range()),
        }
    }
}
