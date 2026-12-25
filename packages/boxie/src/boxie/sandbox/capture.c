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
    ARCHIVE_ENTRY_SIZE = 128
};
enum { FRAME_STDOUT = 1, FRAME_STDERR, FRAME_END, FRAME_FILE, FRAME_FILE_DATA };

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
    if (getpid() != 1 || argc < 6 || strcmp(argv[4], "--") || argv[5][0] != '/') return FAILURE;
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
            execv(argv[5], argv + 5);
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
