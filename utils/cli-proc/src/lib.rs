#![doc = include_str!("../README.md")]

use std::{
    env,
    ffi::OsString,
    fs, io,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

#[must_use]
pub fn root() -> PathBuf {
    env::var_os("SANCTUARY_SYSROOT").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// # Errors
/// Returns an I/O error for a missing or unreadable procfs file.
pub fn read(root: &Path, name: &str) -> io::Result<String> {
    let path = root.join("proc").join(name);
    fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: OsString,
    pub arguments: Vec<OsString>,
    pub executable: Option<PathBuf>,
    pub state: u8,
    pub group: u32,
    pub session: u32,
    pub tty: u32,
    pub cpu_ticks: u64,
    pub nice: i32,
    pub start_ticks: u64,
}

fn process(dir: &Path, pid: u32) -> Option<Process> {
    let record = fs::read(dir.join("stat")).ok()?;
    let start = record.iter().position(|b| *b == b'(')?.checked_add(1)?;
    let end = record.iter().rposition(|b| *b == b')')?;
    let name = OsString::from_vec(record.get(start..end)?.to_vec());
    let mut tail = std::str::from_utf8(record.get(end.checked_add(1)?..)?)
        .ok()?
        .split_ascii_whitespace();
    let state = *tail.next()?.as_bytes().first()?;
    let parent = tail.next()?.parse().ok()?;
    let mut tail = tail.enumerate();
    let mut group = 0;
    let mut session = 0;
    let mut tty = 0;
    let mut cpu_ticks = 0u64;
    let mut nice = 0;
    let mut start_ticks = 0;
    for (index, field) in &mut tail {
        match index {
            0 => group = field.parse().unwrap_or_default(),
            1 => session = field.parse().unwrap_or_default(),
            2 => tty = field.parse().unwrap_or_default(),
            9 | 10 => cpu_ticks = cpu_ticks.saturating_add(field.parse().unwrap_or_default()),
            14 => nice = field.parse().unwrap_or_default(),
            17 => start_ticks = field.parse().unwrap_or_default(),
            _ => {}
        }
    }
    let bytes = fs::read(dir.join("cmdline")).unwrap_or_default();
    let arguments = if bytes.is_empty() {
        Vec::new()
    } else {
        bytes
            .strip_suffix(b"\0")
            .unwrap_or(&bytes)
            .split(|b| *b == 0)
            .map(|s| OsString::from_vec(s.to_vec()))
            .collect()
    };
    Some(Process {
        pid,
        parent,
        name,
        arguments,
        executable: fs::read_link(dir.join("exe")).ok(),
        state,
        group,
        session,
        tty,
        cpu_ticks,
        nice,
        start_ticks,
    })
}

/// # Errors
/// Returns an error when the procfs root cannot be enumerated.
pub fn processes(root: &Path) -> io::Result<Vec<Process>> {
    let mut table = Vec::new();
    for entry in fs::read_dir(root.join("proc"))? {
        let entry = entry?;
        if let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse().ok())
            && let Some(p) = process(&entry.path(), pid)
        {
            table.push(p);
        }
    }
    table.sort_unstable_by_key(|p| p.pid);
    Ok(table)
}

/// Lists a process or all its thread identifiers in numeric order.
///
/// # Errors
/// Returns an error if the task directory cannot be read.
pub fn task_ids(root: &Path, pid: u32, all: bool) -> io::Result<Vec<u32>> {
    if !all {
        return Ok(vec![pid]);
    }
    let mut tids = Vec::new();
    for entry in fs::read_dir(root.join("proc").join(pid.to_string()).join("task"))? {
        if let Some(id) = entry?.file_name().to_str().and_then(|s| s.parse().ok()) {
            tids.push(id);
        }
    }
    tids.sort_unstable();
    Ok(tids)
}
