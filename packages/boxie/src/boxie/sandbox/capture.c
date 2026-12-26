/* PID 1 for a noninteractive Boxie job. Only this process owns Docker stdout.
 * The log carries unwrapped base64, so the driver splits it at its own buffer
 * size instead of at every newline the workload prints.
 * Decoded, a frame is type:u8, length:u32be, payload. The final record proves
 * every stream finished and binds the byte counts and exit code to this launch. */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/random.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum {
    FAILURE = 125,
    CHUNK_SIZE = 32768,
    NONCE_SIZE = 16,
    MAX_DEPTH = 32,
    MAX_FILES = 1000,
    MAX_CHANGES = 10000,
    ARCHIVE_ENTRY_SIZE = 128
};
enum {
    FRAME_STDOUT = 1,
    FRAME_STDERR,
    FRAME_END,
    FRAME_FILE,
    FRAME_FILE_DATA,
    FRAME_CHANGE,
    FRAME_CHANGES_END
};

struct output {
    uint8_t type;
    size_t pending;
    uint64_t retained, total;
    uint8_t data[CHUNK_SIZE];
};

struct saved_files {
    uint32_t count;
    uint64_t bytes;
    uint8_t omitted;
};

struct changes {
    uint32_t count;
    uint8_t omitted, full;
};

static struct output outputs[2] = {{.type = FRAME_STDOUT}, {.type = FRAME_STDERR}};
static const char *output_directory;
static uint64_t remaining;
static uint8_t plain[3 * 16384];
static size_t plain_size;

static void write_all(int fd, const uint8_t *data, size_t size) {
    while (size) {
        ssize_t written = write(fd, data, size);
        if (written < 0 && errno == EINTR) continue;
        if (written <= 0) _exit(FAILURE);
        data += written;
        size -= (size_t)written;
    }
}

static void flush_encoded(void) {
    static const char alphabet[] =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    static uint8_t encoded[4 * 16384];
    size_t size = 0;
    for (size_t i = 0; i < plain_size; i += 3) {
        size_t left = plain_size - i;
        uint32_t group = (uint32_t)plain[i] << 16;
        if (left > 1) group |= (uint32_t)plain[i + 1] << 8;
        if (left > 2) group |= plain[i + 2];
        encoded[size++] = (uint8_t)alphabet[group >> 18];
        encoded[size++] = (uint8_t)alphabet[group >> 12 & 63];
        encoded[size++] = left > 1 ? (uint8_t)alphabet[group >> 6 & 63] : '=';
        encoded[size++] = left > 2 ? (uint8_t)alphabet[group & 63] : '=';
    }
    plain_size = 0;
    write_all(STDOUT_FILENO, encoded, size);
}

static void emit(const uint8_t *data, size_t size) {
    while (size) {
        size_t part = sizeof(plain) - plain_size;
        if (part > size) part = size;
        memcpy(plain + plain_size, data, part);
        plain_size += part;
        data += part;
        size -= part;
        if (plain_size == sizeof(plain)) flush_encoded();
    }
}

static void write_frame(uint8_t type, const uint8_t *data, uint32_t size) {
    uint8_t header[5] = {type, size >> 24, size >> 16, size >> 8, size};
    emit(header, sizeof(header));
    emit(data, size);
}

static void put_count(uint8_t *dest, uint64_t count) {
    for (int i = 7; i >= 0; --i) {
        dest[i] = (uint8_t)count;
        count >>= 8;
    }
}

static void close_inherited(void) {
#ifdef SYS_close_range
    if (syscall(SYS_close_range, 3U, UINT_MAX, 0) == 0) return;
#endif
    struct rlimit limit;
    if (getrlimit(RLIMIT_NOFILE, &limit) < 0 || limit.rlim_cur > INT_MAX) _exit(FAILURE);
    for (int fd = 3; fd < (int)limit.rlim_cur; ++fd) close(fd);
}

static void wake_parent(int sig) { (void)sig; }

static void flush_output(struct output *output) {
    if (output->pending) write_frame(output->type, output->data, (uint32_t)output->pending);
    output->pending = 0;
}

static void copy_output(struct pollfd *fd, struct output *output) {
    uint8_t buf[CHUNK_SIZE];
    ssize_t size = read(fd->fd, buf, sizeof(buf));
    if (size < 0 && errno == EINTR) return;
    if (size < 0) _exit(FAILURE);
    if (size == 0) {
        close(fd->fd);
        fd->fd = -1;
        return;
    }
    output->total += (uint64_t)size;
    size_t kept = (uint64_t)size < remaining ? (size_t)size : (size_t)remaining;
    remaining -= kept;
    output->retained += kept;
    for (size_t offset = 0; offset < kept;) {
        size_t part = sizeof(output->data) - output->pending;
        if (part > kept - offset) part = kept - offset;
        memcpy(output->data + output->pending, buf + offset, part);
        output->pending += part;
        offset += part;
        if (output->pending == sizeof(output->data)) flush_output(output);
    }
}

/* Every workload process is gone, so the tree cannot change underneath this. */
static void save_file(int fd, const struct stat *info, const char *path, struct saved_files *saved) {
    size_t length = strlen(path);
    uint64_t size = (uint64_t)info->st_size;
    uint64_t overhead = ARCHIVE_ENTRY_SIZE + 2 * (uint64_t)length;
    if (saved->count == MAX_FILES || overhead > remaining || size > remaining - overhead) {
        saved->omitted = 1;
        return;
    }
    remaining -= overhead + size;
    uint8_t header[9 + PATH_MAX];
    header[0] = (info->st_mode & S_IXUSR) != 0;
    put_count(header + 1, size);
    memcpy(header + 9, path, length);
    write_frame(FRAME_FILE, header, (uint32_t)(9 + length));
    uint8_t buf[CHUNK_SIZE];
    for (uint64_t left = size; left;) {
        ssize_t part = read(fd, buf, left < sizeof(buf) ? (size_t)left : sizeof(buf));
        if (part < 0 && errno == EINTR) continue;
        if (part <= 0) _exit(FAILURE);
        write_frame(FRAME_FILE_DATA, buf, (uint32_t)part);
        left -= (uint64_t)part;
    }
    saved->count++;
    saved->bytes += size;
}

static void save_directory(int fd, char *path, size_t length, int depth, struct saved_files *saved) {
    DIR *directory = fdopendir(fd);
    if (directory == NULL) {
        close(fd);
        saved->omitted = 1;
        return;
    }
    while (!saved->omitted) {
        errno = 0;
        struct dirent *entry = readdir(directory);
        if (entry == NULL) {
            if (errno) saved->omitted = 1;
            break;
        }
        const char *name = entry->d_name;
        if (!strcmp(name, ".") || !strcmp(name, "..")) continue;
        struct stat info;
        if (fstatat(dirfd(directory), name, &info, AT_SYMLINK_NOFOLLOW) < 0) {
            saved->omitted = 1;
            break;
        }
        if (!S_ISREG(info.st_mode) && !S_ISDIR(info.st_mode)) continue;
        size_t name_length = strlen(name);
        size_t next = length + (length != 0) + name_length;
        int child = -1;
        if (next < PATH_MAX && depth < MAX_DEPTH)
            child = openat(dirfd(directory), name,
                           O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
        if (child < 0) {
            saved->omitted = 1;
            break;
        }
        if (length) path[length] = '/';
        memcpy(path + next - name_length, name, name_length + 1);
        if (S_ISDIR(info.st_mode)) {
            save_directory(child, path, next, depth + 1, saved);
        } else {
            save_file(child, &info, path, saved);
            close(child);
        }
        path[length] = 0;
    }
    closedir(directory);
}

static struct saved_files save_outputs(void) {
    struct saved_files saved = {0, 0, 0};
    char path[PATH_MAX] = "";
    int fd = open(output_directory, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
    if (fd >= 0) save_directory(fd, path, 0, 0, &saved);
    else if (errno != ENOENT) saved.omitted = 1;
    return saved;
}

static void report(uint8_t kind, const char *path, size_t length, mode_t mode, struct changes *changes) {
    size_t slash = S_ISDIR(mode) ? 1 : 0;
    /* The supervisor stores each change with its kind and a terminator. */
    uint64_t size = 2 + (uint64_t)length + slash;
    if (changes->count == MAX_CHANGES || size > remaining) {
        changes->omitted = changes->full = 1;
        return;
    }
    remaining -= size;
    uint8_t change[2 + PATH_MAX];
    change[0] = kind;
    memcpy(change + 1, path, length);
    change[1 + length] = '/';
    write_frame(FRAME_CHANGE, change, (uint32_t)(1 + length + slash));
    changes->count++;
}

static size_t read_part(int fd, uint8_t *buf, size_t size, int *failed) {
    size_t filled = 0;
    while (filled < size) {
        ssize_t part = read(fd, buf + filled, size - filled);
        if (part < 0 && errno == EINTR) continue;
        if (part < 0) *failed = 1;
        if (part <= 0) break;
        filled += (size_t)part;
    }
    return filled;
}

/* Return whether the contents differ, or -1 if they cannot be read. */
static int files_differ(int before, int after, const char *name) {
    static uint8_t old[CHUNK_SIZE], new[CHUNK_SIZE];
    int flags = O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK;
    int first = openat(before, name, flags), second = openat(after, name, flags);
    int failed = first < 0 || second < 0, differ = 0;
    while (!failed && !differ) {
        size_t size = read_part(first, old, sizeof(old), &failed);
        differ = read_part(second, new, sizeof(new), &failed) != size || memcmp(old, new, size);
        if (size < sizeof(old)) break;
    }
    if (first >= 0) close(first);
    if (second >= 0) close(second);
    return failed ? -1 : differ;
}

static int links_differ(int before, int after, const char *name) {
    static char old[PATH_MAX], new[PATH_MAX];
    ssize_t first = readlinkat(before, name, old, sizeof(old));
    ssize_t second = readlinkat(after, name, new, sizeof(new));
    if (first < 0 || second < 0) return -1;
    return first != second || memcmp(old, new, (size_t)first);
}

static int entries_differ(int before, int after, const char *name, const struct stat *old,
                          const struct stat *new) {
    if (old->st_mode != new->st_mode) return 1;
    if (S_ISLNK(new->st_mode)) return links_differ(before, after, name);
    if (!S_ISREG(new->st_mode)) return 0;
    if (old->st_size != new->st_size) return 1;
    /* The copy started with the original's change times, which a workload cannot set. */
    if (old->st_ctim.tv_sec == new->st_ctim.tv_sec && old->st_ctim.tv_nsec == new->st_ctim.tv_nsec)
        return 0;
    return files_differ(before, after, name);
}

static DIR *open_directory(int parent, const char *name) {
    int fd = openat(parent, name, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
    DIR *directory = fd < 0 ? NULL : fdopendir(fd);
    if (directory == NULL && fd >= 0) close(fd);
    return directory;
}

/* Return the next entry after appending its name to the path, or NULL at the end. */
static const char *next_entry(DIR *directory, char *path, size_t length, size_t *next,
                              struct changes *changes) {
    while (!changes->full) {
        errno = 0;
        struct dirent *entry = readdir(directory);
        if (entry == NULL) {
            if (errno) changes->omitted = 1;
            return NULL;
        }
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
        size_t size = strlen(entry->d_name);
        *next = length + (length != 0) + size;
        if (*next >= PATH_MAX) {
            changes->omitted = 1;
            continue;
        }
        if (length) path[length] = '/';
        memcpy(path + *next - size, entry->d_name, size + 1);
        return path + *next - size;
    }
    return NULL;
}

/* Without a directory from before, everything in the other one was added. */
static void compare(DIR *before, DIR *after, char *path, size_t length, int depth,
                    struct changes *changes) {
    const char *name;
    size_t next;
    while ((name = next_entry(after, path, length, &next, changes))) {
        struct stat old, new;
        if (fstatat(dirfd(after), name, &new, AT_SYMLINK_NOFOLLOW) < 0) {
            changes->omitted = 1;
            continue;
        }
        int existed = before && fstatat(dirfd(before), name, &old, AT_SYMLINK_NOFOLLOW) == 0;
        if (before && !existed && errno != ENOENT) {
            changes->omitted = 1;
            continue;
        }
        if (existed) {
            int differ = entries_differ(dirfd(before), dirfd(after), name, &old, &new);
            if (differ < 0) changes->omitted = 1;
            if (differ > 0) report('M', path, next, new.st_mode, changes);
        } else {
            report('A', path, next, new.st_mode, changes);
        }
        if (!S_ISDIR(new.st_mode)) continue;
        int compared = existed && S_ISDIR(old.st_mode);
        DIR *current = depth < MAX_DEPTH ? open_directory(dirfd(after), name) : NULL;
        DIR *previous = current && compared ? open_directory(dirfd(before), name) : NULL;
        if (current == NULL || (compared && previous == NULL)) changes->omitted = 1;
        else compare(previous, current, path, next, depth + 1, changes);
        if (current) closedir(current);
        if (previous) closedir(previous);
    }
    while (before && (name = next_entry(before, path, length, &next, changes))) {
        struct stat old, new;
        if (fstatat(dirfd(after), name, &new, AT_SYMLINK_NOFOLLOW) == 0) continue;
        if (errno != ENOENT || fstatat(dirfd(before), name, &old, AT_SYMLINK_NOFOLLOW) < 0)
            changes->omitted = 1;
        else report('D', path, next, old.st_mode, changes);
    }
}

static void report_changes(const char *original) {
    struct changes changes = {0, 0, 0};
    char path[PATH_MAX] = "";
    DIR *before = open_directory(AT_FDCWD, original);
    DIR *after = open_directory(AT_FDCWD, "/workspace");
    struct stat old, new;
    if (before && after && fstat(dirfd(before), &old) == 0 && fstat(dirfd(after), &new) == 0) {
        if (old.st_mode != new.st_mode) report('M', ".", 1, new.st_mode, &changes);
        compare(before, after, path, 0, 0, &changes);
    } else {
        changes.omitted = 1;
    }
    write_frame(FRAME_CHANGES_END, &changes.omitted, 1);
}

static uint64_t parse_count(const char *text) {
    char *end;
    errno = 0;
    unsigned long long value = strtoull(text, &end, 10);
    if (errno || end == text || *end || value == 0) _exit(FAILURE);
    return value;
}

static int64_t seconds(clockid_t clock) {
    struct timespec now;
    if (clock_gettime(clock, &now) < 0) _exit(FAILURE);
    return now.tv_sec;
}

int main(int argc, char **argv) {
    if (getpid() != 1 || argc < 6) return FAILURE;
    /* Only a dry run names the original that its workspace was copied from. */
    const char *original = strcmp(argv[4], "--") ? argv[4] : NULL;
    char **command = argv + (original ? 6 : 5);
    if (strcmp(command[-1], "--") || command[0] == NULL || command[0][0] != '/') return FAILURE;
    output_directory = argv[3];
    remaining = parse_count(argv[1]);
    /* The supervisor enforces the exact deadline. This bounds a job whose
     * supervisor never comes back, however long it queued before it started. */
    int64_t deadline =
        seconds(CLOCK_MONOTONIC) + (int64_t)parse_count(argv[2]) - seconds(CLOCK_REALTIME);
    /* Block the same-UID workload from reopening PID 1's Docker output via procfs. */
    if (prctl(PR_SET_DUMPABLE, 0, 0, 0, 0) < 0) return FAILURE;
    close_inherited();
    if (mkdir(output_directory, 0700) < 0 && errno != EEXIST) return FAILURE;
    int output[2], error[2], exec_status[2];
    if (pipe2(output, O_CLOEXEC) || pipe2(error, O_CLOEXEC) || pipe2(exec_status, O_CLOEXEC))
        return FAILURE;
    sigset_t blocked, prior;
    sigemptyset(&blocked);
    sigaddset(&blocked, SIGCHLD);
    struct sigaction wake = {.sa_handler = wake_parent, .sa_flags = SA_NOCLDSTOP};
    sigemptyset(&wake.sa_mask);
    if (sigaction(SIGCHLD, &wake, NULL) || sigprocmask(SIG_BLOCK, &blocked, &prior)) return FAILURE;
    /* Fix the cookie before the workload can produce a byte. execv replaces
     * the child's address space; neither its argv nor its environment carries it. */
    uint8_t end[NONCE_SIZE + 5 * 8 + 4 + 1 + 1];
    if (getrandom(end, NONCE_SIZE, 0) != NONCE_SIZE) return FAILURE;
    emit((const uint8_t *)"BXJ2", 4);
    emit(end, NONCE_SIZE);
    pid_t child = fork();
    if (child < 0) return FAILURE;
    if (child == 0) {
        if (dup2(output[1], STDOUT_FILENO) >= 0 && dup2(error[1], STDERR_FILENO) >= 0 &&
            sigprocmask(SIG_SETMASK, &prior, NULL) == 0) {
            execv(command[0], command);
        }
        write_all(exec_status[1], (const uint8_t *)"!", 1);
        _exit(FAILURE);
    }
    close(output[1]);
    close(error[1]);
    close(exec_status[1]);
    uint8_t failure;
    ssize_t exec_result;
    do { exec_result = read(exec_status[0], &failure, 1); } while (exec_result < 0 && errno == EINTR);
    close(exec_status[0]);
    if (exec_result != 0) return FAILURE;

    sigset_t wait_mask = prior;
    sigdelset(&wait_mask, SIGCHLD);
    struct pollfd fds[2] = {{output[0], POLLIN, 0}, {error[0], POLLIN, 0}};
    int code = -1;
    while (code < 0 || fds[0].fd >= 0 || fds[1].fd >= 0) {
        int status;
        pid_t reaped;
        while ((reaped = waitpid(-1, &status, WNOHANG)) > 0) {
            if (reaped != child) continue;
            if (WIFEXITED(status)) code = WEXITSTATUS(status);
            else if (WIFSIGNALED(status)) code = 128 + WTERMSIG(status);
            else return FAILURE;
            /* Preserve the ordinary container lifetime when its main command
             * exits with background descendants still holding output pipes.
             * main() required PID 1 in this container's private namespace. */
            if (kill(-1, SIGKILL) < 0 && errno != ESRCH) return FAILURE;
        }
        if (code >= 0 && fds[0].fd < 0 && fds[1].fd < 0) break;
        struct timespec timeout = {.tv_sec = deadline - seconds(CLOCK_MONOTONIC)};
        if (timeout.tv_sec <= 0) return FAILURE;
        if (ppoll(fds, 2, &timeout, &wait_mask) < 0) {
            if (errno == EINTR) continue;
            return FAILURE;
        }
        for (int i = 0; i < 2; ++i) {
            if (fds[i].revents & (POLLERR | POLLNVAL)) return FAILURE;
            if (fds[i].revents & (POLLIN | POLLHUP)) copy_output(&fds[i], &outputs[i]);
        }
    }
    while (waitpid(-1, NULL, 0) > 0 || errno == EINTR) {
    }
    flush_output(&outputs[0]);
    flush_output(&outputs[1]);
    if (original) report_changes(original);
    struct saved_files saved = save_outputs();
    uint8_t *field = end + NONCE_SIZE;
    put_count(field, outputs[0].total);
    put_count(field + 8, outputs[1].total);
    put_count(field + 16, outputs[0].retained);
    put_count(field + 24, outputs[1].retained);
    put_count(field + 32, saved.bytes);
    for (int i = 0; i < 4; ++i) field[40 + i] = (uint8_t)(saved.count >> (24 - 8 * i));
    field[44] = saved.omitted;
    field[45] = (uint8_t)code;
    write_frame(FRAME_END, end, sizeof(end));
    flush_encoded();
    write_all(STDOUT_FILENO, (const uint8_t *)"\n", 1);
    return code;
}
