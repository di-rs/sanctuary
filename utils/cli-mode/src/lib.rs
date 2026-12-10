#![doc = include_str!("../README.md")]

pub mod display;
pub mod file_access;

use nix::sys::stat::{Mode, umask};
use std::str::FromStr;

#[derive(Clone)]
struct Action {
    who: u32,
    implicit: bool,
    operator: u8,
    rights: Vec<u8>,
}

#[derive(Clone)]
enum Rules {
    Numeric(u32, bool),
    Symbolic(Vec<Action>),
}

#[derive(Clone)]
pub struct ModeSpec(Rules);

/// Read the process creation mask before starting any threads.
#[must_use]
#[cfg_attr(
    target_os = "linux",
    allow(
        clippy::useless_conversion,
        reason = "mode_t is u16 on macOS and u32 on Linux"
    )
)]
pub fn process_mask() -> u32 {
    let old = umask(Mode::empty());
    umask(old);
    u32::from(old.bits())
}

/// Convert permission bits into the system's mode type.
///
/// # Errors
///
/// Returns an error if the requested bits exceed the target's mode width.
#[cfg_attr(
    target_os = "linux",
    allow(
        clippy::useless_conversion,
        reason = "mode_t is u16 on macOS and u32 on Linux"
    )
)]
pub fn unix_mode(bits: u32) -> std::io::Result<Mode> {
    let raw = nix::libc::mode_t::try_from(bits).map_err(std::io::Error::other)?;
    Ok(Mode::from_bits_truncate(raw))
}

impl FromStr for ModeSpec {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        if !text.is_empty() && text.bytes().all(|c| (b'0'..=b'7').contains(&c)) {
            let mode = u32::from_str_radix(text, 8).map_err(|e| e.to_string())?;
            if mode > 0o7777 {
                return Err("mode exceeds 7777".into());
            }
            return Ok(Self(Rules::Numeric(mode, text.len() > 4)));
        }
        let mut actions = Vec::new();
        for clause in text.split(',') {
            let mut bytes = clause.as_bytes();
            let mut classes = 0;
            while let Some((&class, rest)) = bytes.split_first() {
                let who = match class {
                    b'u' => 0o4700,
                    b'g' => 0o2070,
                    b'o' => 0o1007,
                    b'a' => 0o7777,
                    _ => break,
                };
                classes |= who;
                bytes = rest;
            }
            if bytes.is_empty() {
                return Err("a symbolic mode needs an action".into());
            }
            while let Some((&operator, rest)) = bytes.split_first() {
                if !matches!(operator, b'+' | b'-' | b'=') {
                    return Err("expected +, -, or =".into());
                }
                let end = rest
                    .iter()
                    .position(|b| matches!(b, b'+' | b'-' | b'='))
                    .unwrap_or(rest.len());
                let (rights, remainder) = rest.split_at(end);
                let copy = rights.iter().any(|r| matches!(r, b'u' | b'g' | b'o'));
                if (copy && rights.len() != 1) || !rights.iter().all(|r| b"rwxXstugo".contains(r)) {
                    return Err("invalid symbolic permissions".into());
                }
                actions.push(Action {
                    who: if classes == 0 { 0o7777 } else { classes },
                    implicit: classes == 0,
                    operator,
                    rights: rights.to_vec(),
                });
                bytes = remainder;
            }
        }
        Ok(Self(Rules::Symbolic(actions)))
    }
}

impl ModeSpec {
    #[must_use]
    pub fn apply(&self, original: u32, mask: u32, directory: bool) -> u32 {
        let old = original & 0o7777;
        match &self.0 {
            Rules::Numeric(n, explicit_special) => {
                if directory && !explicit_special {
                    n | (old & 0o6000)
                } else {
                    *n
                }
            }
            Rules::Symbolic(actions) => actions.iter().fold(old, |mode, a| {
                let mut requested = 0;
                for r in &a.rights {
                    requested |= match r {
                        b'r' => 0o444,
                        b'w' => 0o222,
                        b'x' => 0o111,
                        b'X' if directory || mode & 0o111 != 0 => 0o111,
                        b's' => 0o6000,
                        b't' => 0o1000,
                        b'u' | b'g' | b'o' => {
                            let shift = match r {
                                b'u' => 6,
                                b'g' => 3,
                                _ => 0,
                            };
                            let perm = (mode >> shift) & 7;
                            perm | (perm << 3) | (perm << 6)
                        }
                        _ => 0,
                    };
                }
                let affected = a.who & if a.implicit { !mask } else { u32::MAX };
                let change = requested & affected;
                match a.operator {
                    b'+' => mode | change,
                    b'-' => mode & !change,
                    _ => {
                        let keep_special = if directory && !a.rights.contains(&b's') {
                            mode & 0o6000
                        } else {
                            0
                        };
                        (mode & !a.who) | change | keep_special
                    }
                }
            }),
        }
    }
}
