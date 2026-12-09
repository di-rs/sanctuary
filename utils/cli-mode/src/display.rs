use std::{
    fs::Metadata,
    os::unix::fs::{FileTypeExt, MetadataExt},
};

#[must_use]
pub fn type_info(meta: &Metadata) -> (char, &'static str) {
    let t = meta.file_type();
    if t.is_dir() {
        ('d', "directory")
    } else if t.is_symlink() {
        ('l', "symbolic link")
    } else if t.is_fifo() {
        ('p', "fifo")
    } else if t.is_socket() {
        ('s', "socket")
    } else if t.is_char_device() {
        ('c', "character special file")
    } else if t.is_block_device() {
        ('b', "block special file")
    } else if meta.len() == 0 {
        ('-', "regular empty file")
    } else {
        ('-', "regular file")
    }
}

#[must_use]
pub fn permissions(meta: &Metadata) -> String {
    let mut mode = String::from(type_info(meta).0);
    let bits = meta.mode();
    for (read, write, execute, special, upper, lower) in [
        (0o400, 0o200, 0o100, 0o4000, 'S', 's'),
        (0o040, 0o020, 0o010, 0o2000, 'S', 's'),
        (0o004, 0o002, 0o001, 0o1000, 'T', 't'),
    ] {
        mode.push(if bits & read == 0 { '-' } else { 'r' });
        mode.push(if bits & write == 0 { '-' } else { 'w' });
        mode.push(match (bits & special != 0, bits & execute != 0) {
            (true, true) => lower,
            (true, false) => upper,
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    mode
}
