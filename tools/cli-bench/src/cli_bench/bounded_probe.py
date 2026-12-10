"""Check both sides of the preflight pipeline using native process statuses."""

import signal
import subprocess
import sys


def main(args: list[str]) -> int:
    limit, *command = args
    with subprocess.Popen(command, stdout=subprocess.PIPE) as producer:
        if producer.stdout is None:
            raise RuntimeError("failed to open producer pipe")
        with (
            producer.stdout as pipe,
            subprocess.Popen(["/usr/bin/head", "-c", limit], stdin=pipe) as reader,
        ):
            pipe.close()
            reader_status = reader.wait()
        return int(reader_status != 0 or producer.wait() != -signal.SIGPIPE)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
