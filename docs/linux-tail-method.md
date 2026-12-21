# Timing tail inside the Linux guest

The local ARM64 Linux check compares Sanctuary before and after backward block scanning with the GNU executable from the guest’s read-only Debian filesystem. QEMU uses software CPU emulation on the Mac. The measurements characterize these programs on that guest.

## Inputs and executables

Use Biggie with the `tail` package's two fixture recipes. Its text output contains 100,000 lines and its binary output is 16 MiB.

```sh
biggie text --seed 42 --lines 100000 lines.txt
biggie bytes --seed 42 --bytes 16777216 bytes.bin
```

The original measurements identify development builds `f8923cba` and `344b6809`. Those short IDs do not resolve in the merged history. The [raw samples](measurements/2026-12-10-linux-arm64-tail.csv) identify the executables by digest. For a fresh comparison, use [the backward scan change](https://github.com/di-rs/sanctuary/commit/7ebfe292de27d77583c48d2bc52865e3d89983f9) and its parent. Build both with `cargo build --locked --release -p tail` for the same target and record their revisions and digests separately.

The recorded builds used a locally available October nightly (`db8f076d2`) with `-Zbuild-std=std,panic_abort`, the `aarch64-unknown-linux-musl` target, and Zig's musl linker. The runner used Linux 7.0.14-linuxkit, two virtual CPUs, 768 MiB RAM and QEMU 11.1.4 with TCG. Debian GNU coreutils 9.1 provided `/usr/bin/tail` and `sha256sum`.

The disposable guest exposed the new and prior executables as `/candidate` and `/baseline` and the inputs as `/lines.txt` and `/bytes.bin`. It ran the driver as UID/GID 65532 with `LC_ALL=C`, `TZ=UTC`, and Sanctuary logging disabled. The first three rounds warm the file cache. Each timed round rotates execution order and checks the captured bytes after stopping the clock. The captured elapsed samples include process startup, reading and transporting stdout to the parent. The macOS Hyperfine figures use a separate output-capture path.

## Timing driver

Compile the standalone driver with Rust 2024 and optimizations. The raw sample records are in nanoseconds. [Linux results and samples](cli-measurements.md#linux-arm64-tail-measurements)

```rust
use std::fs::{self, File};
use std::io;
use std::process::{Command, Output, Stdio};
use std::time::Instant;

fn invoke(binary: &str, args: &[&str], stdin: &str) -> io::Result<(u128, Output)> {
    let input = File::open(stdin)?;
    let mut command = Command::new(binary);
    command.args(args).stdin(Stdio::from(input));
    let start = Instant::now();
    let output = command.output()?;
    Ok((start.elapsed().as_nanos(), output))
}

fn main() -> io::Result<()> {
    let binary = ["/candidate", "/baseline", "/usr/bin/tail"];
    let roles = ["candidate", "previous", "gnu"];
    println!(
        "GNU_VERSION {}",
        String::from_utf8_lossy(&Command::new(binary[2]).arg("--version").output()?.stdout)
            .lines()
            .next()
            .unwrap_or("unknown")
    );
    for path in [&binary[..], &["/lines.txt", "/bytes.bin"][..]].concat() {
        let raw = Command::new("/usr/bin/sha256sum").arg(path).output()?;
        assert!(raw.status.success());
        println!(
            "IDENTITY {} {} {}",
            path,
            fs::metadata(path)?.len(),
            String::from_utf8_lossy(&raw.stdout)
                .split_whitespace()
                .next()
                .unwrap()
        );
    }
    let cases: [(&str, &[&str], &str); 3] = [
        ("file-lines", &["-n", "1000", "/lines.txt"], "/dev/null"),
        ("last-lines-stdin", &["-n", "1000", "-"], "/lines.txt"),
        (
            "last-bytes-file",
            &["-c", "65536", "/bytes.bin"],
            "/dev/null",
        ),
    ];
    for (case, args, stdin) in cases {
        let (_, expected) = invoke(binary[2], args, stdin)?;
        assert!(expected.status.success());
        for round in 0..23 {
            for turn in 0..binary.len() {
                let index = (round + turn) % binary.len();
                let (time, result) = invoke(binary[index], args, stdin)?;
                assert!(result.status.success() && result.stderr.is_empty());
                assert_eq!(result.stdout, expected.stdout);
                if round >= 3 {
                    println!("SAMPLE {case} {} {} {time}", roles[index], round - 2);
                }
            }
        }
    }
    let (_, expected) = invoke(binary[2], &["-n", "1"], "/lines.txt")?;
    let (_, actual) = invoke(binary[0], &["-n", "1"], "/lines.txt")?;
    assert!(
        actual.status.success() && expected.status.success() && actual.stdout == expected.stdout
    );
    println!("GNU_DEFAULT_STDIN_PASSED");
    Ok(())
}
```
