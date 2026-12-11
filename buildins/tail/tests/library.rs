use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use tail::{TakeValue, print_bytes, print_stream_bytes, print_stream_lines};

#[test]
fn stream_and_seek_bytes_agree() {
    let input = b"\0\xffA\r\nz";
    for (count, expected) in [
        (TakeValue::PlusZero, input.as_slice()),
        (TakeValue::TakeNum(i64::MIN), input.as_slice()),
        (TakeValue::TakeNum(-99), input.as_slice()),
        (TakeValue::TakeNum(-3), b"\r\nz".as_slice()),
        (TakeValue::TakeNum(-1), b"z".as_slice()),
        (TakeValue::TakeNum(0), b"".as_slice()),
        (TakeValue::TakeNum(1), input.as_slice()),
        (TakeValue::TakeNum(3), b"A\r\nz".as_slice()),
        (TakeValue::TakeNum(i64::MAX), b"".as_slice()),
    ] {
        for (bytes, wanted) in [
            (input.as_slice(), expected),
            (b"".as_slice(), b"".as_slice()),
        ] {
            let mut stream = Vec::new();
            print_stream_bytes(BufReader::with_capacity(2, bytes), &mut stream, count).unwrap();
            let mut seek = Vec::new();
            print_bytes(
                Cursor::new(bytes),
                &mut seek,
                count,
                u64::try_from(bytes.len()).unwrap(),
            )
            .unwrap();
            assert_eq!(stream, wanted, "stream {count:?}");
            assert_eq!(seek, wanted, "seek {count:?}");
        }
    }
}

#[test]
fn zero_count_drains_both_stream_modes() {
    let input = b"first\nlast";
    let mut bytes = Cursor::new(input);
    let mut lines = Cursor::new(input);
    let mut output = Vec::new();
    let zero = TakeValue::TakeNum(0);

    print_stream_bytes(&mut bytes, &mut output, zero).unwrap();
    print_stream_lines(&mut lines, &mut output, zero).unwrap();

    let end = u64::try_from(input.len()).unwrap();
    assert_eq!(bytes.position(), end);
    assert_eq!(lines.position(), end);
    assert_eq!(output.as_slice(), b"");
}

struct BrokenReader;
impl Read for BrokenReader {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}
impl Seek for BrokenReader {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Ok(0)
    }
}

#[test]
fn read_errors_reach_the_caller() {
    let stream = print_stream_bytes(
        BufReader::new(BrokenReader),
        Vec::new(),
        TakeValue::PlusZero,
    );
    let seek = print_bytes(BrokenReader, Vec::new(), TakeValue::PlusZero, 1);
    for result in [stream, seek] {
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }
}

#[derive(Default)]
struct ShortWriter {
    bytes: Vec<u8>,
    fail_after: Option<usize>,
    flushes: usize,
}
impl Write for ShortWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.fail_after == Some(self.bytes.len()) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        if let Some(byte) = bytes.first() {
            self.bytes.push(*byte);
            Ok(1)
        } else {
            Ok(0)
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flushes = self.flushes.saturating_add(1);
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn partial_writes_are_completed_and_flushing_belongs_to_the_caller() {
    let mut writer = ShortWriter::default();
    print_stream_bytes(Cursor::new(b"abc"), &mut writer, TakeValue::PlusZero).unwrap();
    assert_eq!(writer.bytes, b"abc");
    assert_eq!(writer.flushes, 0);
    assert_eq!(
        writer.flush().unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn write_failure_preserves_the_accepted_prefix() {
    for stream in [true, false] {
        let mut writer = ShortWriter {
            fail_after: Some(1),
            ..ShortWriter::default()
        };
        let result = if stream {
            print_stream_bytes(Cursor::new(b"abc"), &mut writer, TakeValue::PlusZero)
        } else {
            print_bytes(Cursor::new(b"abc"), &mut writer, TakeValue::PlusZero, 3)
        };
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(writer.bytes, b"a");
        assert_eq!(writer.flushes, 0);
    }
}

#[test]
fn seekable_lines_match_streams_across_block_edges_and_start_offsets() {
    for padding in [8191, 8192, 8193] {
        let mut input = Vec::from(b"skip\n".as_slice());
        input.extend(std::iter::repeat_n(0xff, padding));
        input.extend_from_slice(b"\n\n\0last");
        for trailing_newline in [false, true] {
            if trailing_newline {
                input.push(b'\n');
            }
            for offset in [0, 5, 24, input.len()] {
                let (_, remaining) = input.split_at(offset);
                for count in [-200, -3, -2, -1, 0, 1, 2, 20] {
                    let count = TakeValue::TakeNum(count);
                    let mut seekable = Cursor::new(&input);
                    seekable.set_position(u64::try_from(offset).unwrap());
                    let mut actual = Vec::new();
                    tail::print_file_lines(
                        &mut seekable,
                        &mut actual,
                        count,
                        u64::try_from(input.len()).unwrap(),
                    )
                    .unwrap();
                    let mut expected = Vec::new();
                    tail::print_stream_lines(remaining, &mut expected, count).unwrap();
                    assert_eq!(actual, expected);
                    assert_eq!(seekable.position(), u64::try_from(input.len()).unwrap());
                }
            }
        }
    }
}
