"""Workspace disk images and the loop devices through which Docker mounts them."""

import contextlib
import errno
import fcntl
import os
import stat
import struct
import subprocess
import time
from pathlib import Path

from boxie.persistence.atomic import sync_directory

LOOP_MAJOR = 7
LOOP_CONTROL = os.makedev(10, 237)
LOOP_CONFIGURE, LOOP_CTL_ADD, LOOP_CTL_REMOVE = 0x4C0A, 0x4C80, 0x4C81
LO_FLAGS_AUTOCLEAR = 4
BLOCK_SIZE = 4096
# struct loop_config: the backing file, the block size, a loop_info64 with only flags set, padding.
LOOP_CONFIG = struct.Struct("<II 52x I 176x 64x")
SANDBOX_USER = "65534:65534"
DETACH_SECONDS = 5


def _device(name: str, kind: int, number: int) -> str:
    """Open a node of our own: a container's /dev does not follow the host's."""
    path = f"/dev/{name}"
    with contextlib.suppress(FileExistsError):
        os.mknod(path, 0o600 | kind, number)
    return path


def _control(request: int, device: int) -> None:
    path = _device("loop-control", stat.S_IFCHR, LOOP_CONTROL)
    descriptor = os.open(path, os.O_RDWR | os.O_CLOEXEC)
    try:
        fcntl.ioctl(descriptor, request, device)
    finally:
        os.close(descriptor)


def create_image(image: Path, size: int) -> None:
    """Reserve every byte now, so that a full server cannot break a box that already exists."""
    image.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    partial = image.with_suffix(".partial")
    partial.unlink(missing_ok=True)
    try:
        descriptor = os.open(partial, os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600)
        try:
            os.posix_fallocate(descriptor, 0, size)
        finally:
            os.close(descriptor)
        _run(
            "mkfs.ext4",
            "-qF",
            *("-b", str(BLOCK_SIZE), "-m", "0", "-O", "^resize_inode"),
            *("-E", f"nodiscard,root_owner={SANDBOX_USER}"),
            str(partial),
        )
        _run("debugfs", "-w", "-R", "rmdir lost+found", str(partial))
        _run("debugfs", "-w", "-R", "set_inode_field <2> mode 040700", str(partial))
        # debugfs reports success even when its command failed.
        root = _run("debugfs", "-R", "stat <2>", str(partial))
        if "Mode:  0700" not in root or "lost+found" in _run(
            "debugfs", "-R", "ls -l <2>", str(partial)
        ):
            raise RuntimeError("box workspace preparation failed")
        with partial.open("rb") as content:
            os.fsync(content.fileno())
        os.replace(partial, image)
        sync_directory(image.parent)
    finally:
        partial.unlink(missing_ok=True)


def copy_image(source: Path, target: Path, *, reserve: bool = True) -> None:
    """Copy a detached image, so a dry run finds the same files, free space and timestamps."""
    if target.exists():
        return
    partial = target.with_suffix(".partial")
    partial.unlink(missing_ok=True)
    try:
        with source.open("rb") as original, partial.open("xb") as copy:
            os.fchmod(copy.fileno(), 0o600)
            size = os.fstat(original.fileno()).st_size
            if reserve:
                os.posix_fallocate(copy.fileno(), 0, size)
            else:
                os.ftruncate(copy.fileno(), size)
            offset = 0
            while offset < size:
                try:
                    offset = os.lseek(original.fileno(), offset, os.SEEK_DATA)
                except OSError as error:
                    # Nothing but holes is left.
                    if error.errno != errno.ENXIO:
                        raise
                    break
                end = os.lseek(original.fileno(), offset, os.SEEK_HOLE)
                while offset < end:
                    copied = os.copy_file_range(
                        original.fileno(), copy.fileno(), end - offset, offset, offset
                    )
                    if not copied:
                        raise RuntimeError("box image ended early")
                    offset += copied
            os.fsync(copy.fileno())
        os.replace(partial, target)
        sync_directory(target.parent)
    finally:
        partial.unlink(missing_ok=True)


def _run(*command: str) -> str:
    return subprocess.run(
        command, check=True, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL
    ).stdout


def attach_image(image: Path, device: int) -> int:
    """Attach the image until the last user is gone: this descriptor, or Docker's mount."""
    with image.open("r+b") as backing:
        config = LOOP_CONFIG.pack(backing.fileno(), BLOCK_SIZE, LO_FLAGS_AUTOCLEAR)
        give_up = time.monotonic() + DETACH_SECONDS
        while True:
            try:
                return _configure(device, config)
            except OSError as error:
                # The kernel may still be detaching the previous run or removing its device.
                if error.errno not in (errno.EBUSY, errno.ENXIO) or time.monotonic() > give_up:
                    raise
            time.sleep(0.05)


def _configure(device: int, config: bytes) -> int:
    with contextlib.suppress(FileExistsError):
        _control(LOOP_CTL_ADD, device)
    path = _device(f"loop{device}", stat.S_IFBLK, os.makedev(LOOP_MAJOR, device))
    # Keeping this open between attempts would stop the kernel from detaching the previous run.
    descriptor = os.open(path, os.O_RDWR | os.O_CLOEXEC)
    try:
        fcntl.ioctl(descriptor, LOOP_CONFIGURE, config)
    except BaseException:
        os.close(descriptor)
        raise
    return descriptor


def is_attached(device: int) -> bool:
    return Path(f"/sys/block/loop{device}/loop/backing_file").exists()


def remove_device(device: int) -> None:
    """Fail while anything uses the device."""
    try:
        _control(LOOP_CTL_REMOVE, device)
    except OSError as error:
        if error.errno != errno.ENODEV:
            raise


def delete_image(image: Path, device: int) -> None:
    """Fail while anything still uses the device, before any file is gone."""
    remove_device(device)
    with contextlib.suppress(FileNotFoundError):
        os.unlink(f"/dev/loop{device}")
    image.with_suffix(".partial").unlink(missing_ok=True)
    image.unlink(missing_ok=True)
    if image.parent.is_dir():
        sync_directory(image.parent)
