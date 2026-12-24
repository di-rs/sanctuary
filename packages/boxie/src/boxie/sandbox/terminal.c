/* PID 1 for a Boxie terminal. It owns the PTY, so the shell outlives the
 * supervisor. Docker carries bytes only while a supervisor is attached, which
 * may stop or start in the middle of a message in either direction:
 *   - commands are lines ending in "." and a newline, so a cut line is ignored
 *   - a supervisor skips output until the nonce from its own sync command
 * Two supervisors may be attached for a while, and each sees every reply.
 * A message to the supervisor is type:u8, length:u32be, payload. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

enum {
    FAILURE = 125,
    MAX_PAYLOAD = 16 * 1024,
    REPLAY_BYTES = 1024 * 1024,
    MAX_FRAMES = 4096,
    MAX_LINE = 8192,
    INPUT_LIMIT = 1024 * 1024,
    MAX_REPLIES = 8,
    NONCE_SIZE = 32,
    FLUSH_SECONDS = 10
};
enum { FRAME_OUTPUT = 1, FRAME_RESIZED, FRAME_SYNCED };

struct frame {
    uint64_t sequence, end;
    uint32_t size;
    struct winsize window;
};

static struct frame frames[MAX_FRAMES];
static uint64_t tail, total;
static size_t retained_frames, retained_bytes;
static uint8_t retained[REPLAY_BYTES];
static uint8_t input[INPUT_LIMIT];
static size_t input_size;
static struct winsize window = {.ws_row = 24, .ws_col = 80};
static int synced;

/* Output is never written with a blocking call: a supervisor that stops reading
 * must not stop commands or the deadline. */
struct reply {
    int type;
    uint64_t after, value;
    uint8_t nonce[NONCE_SIZE];
    struct winsize window;
};
static struct reply replies[MAX_REPLIES];
static size_t reply_count;
static uint64_t sent;
static uint8_t message[5 + 20 + MAX_PAYLOAD];
static size_t message_size, message_offset;

static uint8_t *put(uint8_t *dest, uint64_t value, int bytes) {
    for (int i = bytes - 1; i >= 0; --i) {
        dest[i] = (uint8_t)value;
        value >>= 8;
    }
    return dest + bytes;
}

static void compose_output(const struct frame *frame) {
    uint8_t *next = message;
    next = put(next, FRAME_OUTPUT, 1);
    next = put(next, 20 + frame->size, 4);
    next = put(next, frame->sequence, 8);
    next = put(next, frame->end, 8);
    next = put(next, frame->window.ws_col, 2);
    next = put(next, frame->window.ws_row, 2);
    size_t start = (frame->end - frame->size) % REPLAY_BYTES;
    size_t part = REPLAY_BYTES - start;
    if (part > frame->size) part = frame->size;
    memcpy(next, retained + start, part);
    memcpy(next + part, retained, frame->size - part);
    message_size = (size_t)(next - message) + frame->size;
    sent = frame->sequence;
}

static const struct frame *next_frame(void) {
    uint64_t oldest = tail - retained_frames;
    if (sent < oldest) sent = oldest;
    return sent < tail ? &frames[sent % MAX_FRAMES] : NULL;
}

/* While a supervisor is attached, a full pipe slows the shell instead of dropping output. */
static int backlogged(void) {
    const struct frame *frame = synced ? next_frame() : NULL;
    return frame && (tail - sent >= MAX_FRAMES / 2 ||
                     total - frame->end + frame->size >= REPLAY_BYTES / 2);
}

static void queue_reply(struct reply reply) {
    if (reply_count == MAX_REPLIES) memmove(replies, replies + 1, --reply_count * sizeof(reply));
    replies[reply_count++] = reply;
}

static void compose_reply(size_t index) {
    struct reply reply = replies[index];
    memmove(replies + index, replies + index + 1, (--reply_count - index) * sizeof(reply));
    uint8_t *next = put(message, (uint64_t)reply.type, 1);
    if (reply.type == FRAME_SYNCED) {
        sent = reply.value < tail ? reply.value : tail;
        synced = 1;
        next = put(next, NONCE_SIZE + 12, 4);
        memcpy(next, reply.nonce, NONCE_SIZE);
        next = put(next + NONCE_SIZE, tail, 8);
        reply.window = window;
    } else {
        next = put(next, 12, 4);
        next = put(next, reply.value, 8);
    }
    next = put(next, reply.window.ws_col, 2);
    next = put(next, reply.window.ws_row, 2);
    message_size = (size_t)(next - message);
}

/* Returns whether bytes are waiting for the supervisor. */
static int compose_next(void) {
    if (message_offset < message_size) return 1;
    message_offset = message_size = 0;
    for (size_t i = 0; i < reply_count; ++i) {
        if (replies[i].type == FRAME_SYNCED || (synced && sent >= replies[i].after)) {
            compose_reply(i);
            return 1;
        }
    }
    const struct frame *frame = synced ? next_frame() : NULL;
    if (frame) compose_output(frame);
    return frame != NULL;
}

static void flush_messages(void) {
    while (compose_next()) {
        ssize_t written =
            write(STDOUT_FILENO, message + message_offset, message_size - message_offset);
        if (written < 0 && errno == EINTR) continue;
        if (written < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return;
        if (written <= 0) _exit(FAILURE);
        message_offset += (size_t)written;
    }
}

static void retain(const uint8_t *data, uint32_t size) {
    while (retained_frames == MAX_FRAMES || retained_bytes + size > REPLAY_BYTES)
        retained_bytes -= frames[(tail - retained_frames--) % MAX_FRAMES].size;
    size_t start = total % REPLAY_BYTES;
    size_t part = REPLAY_BYTES - start;
    if (part > size) part = size;
    memcpy(retained + start, data, part);
    memcpy(retained, data + part, size - part);
    struct frame *frame = &frames[tail++ % MAX_FRAMES];
    total += size;
    retained_frames++;
    retained_bytes += size;
    *frame = (struct frame){.sequence = tail, .end = total, .size = size, .window = window};
}

/* Returns 0 once no process can write to the terminal any more. */
static int copy_output(int terminal) {
    uint8_t data[MAX_PAYLOAD];
    ssize_t size = read(terminal, data, sizeof(data));
    if (size > 0) retain(data, (uint32_t)size);
    return size > 0 || (size < 0 && (errno == EINTR || errno == EAGAIN));
}

static int parse_number(char **text, char end, uint64_t *value) {
    char *next;
    if (**text < '0' || **text > '9') return 0;
    errno = 0;
    *value = strtoull(*text, &next, 10);
    if (errno || *next != end) return 0;
    *text = next + 1;
    return 1;
}

static void sync_output(char *text) {
    struct reply reply = {.type = FRAME_SYNCED};
    if (strlen(text) <= NONCE_SIZE || text[NONCE_SIZE] != ' ') return;
    memcpy(reply.nonce, text, NONCE_SIZE);
    text += NONCE_SIZE + 1;
    if (parse_number(&text, 0, &reply.value)) queue_reply(reply);
}

static void resize(int terminal, char *text) {
    uint64_t columns, rows;
    struct reply reply = {.type = FRAME_RESIZED};
    if (!parse_number(&text, ' ', &columns) || !parse_number(&text, ' ', &rows) ||
        !parse_number(&text, 0, &reply.value) || !columns || !rows || columns > USHRT_MAX ||
        rows > USHRT_MAX)
        return;
    window.ws_col = (unsigned short)columns;
    window.ws_row = (unsigned short)rows;
    if (ioctl(terminal, TIOCSWINSZ, &window) < 0) _exit(FAILURE);
    reply.window = window;
    reply.after = tail;
    queue_reply(reply);
}

static int digit(char value) {
    if (value >= '0' && value <= '9') return value - '0';
    if (value >= 'a' && value <= 'f') return value - 'a' + 10;
    return -1;
}

/* A program that never reads its input cannot stop later commands: bytes past
 * the limit are dropped, as a terminal's own full queue drops them. */
static void queue_input(const char *text) {
    size_t length = strlen(text);
    if (length % 2 || length / 2 > sizeof(input) - input_size) return;
    size_t next = input_size;
    for (; *text; text += 2) {
        int high = digit(text[0]), low = digit(text[1]);
        if (high < 0 || low < 0) return;
        input[next++] = (uint8_t)(high << 4 | low);
    }
    input_size = next;
}

static void flush_input(int terminal) {
    while (input_size) {
        ssize_t written = write(terminal, input, input_size);
        if (written < 0 && errno == EINTR) continue;
        if (written <= 0) return;
        input_size -= (size_t)written;
        memmove(input, input + written, input_size);
    }
}

/* Returns 0 when Docker closed the command stream. */
static int read_commands(int terminal) {
    static char line[MAX_LINE];
    static size_t size;
    static int overlong;
    char data[4096];
    ssize_t count = read(STDIN_FILENO, data, sizeof(data));
    if (count <= 0) return count < 0 && (errno == EINTR || errno == EAGAIN);
    for (ssize_t i = 0; i < count; ++i) {
        if (data[i] != '\n') {
            if (size == sizeof(line)) overlong = 1;
            else line[size++] = data[i];
            continue;
        }
        if (!overlong && size >= 3 && line[1] == ' ' && line[size - 1] == '.') {
            line[size - 1] = 0;
            if (line[0] == 'I') queue_input(line + 2);
            else if (line[0] == 'R') resize(terminal, line + 2);
            else if (line[0] == 'S') sync_output(line + 2);
        }
        size = 0;
        overlong = 0;
    }
    return 1;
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

static int64_t seconds(clockid_t clock) {
    struct timespec now;
    if (clock_gettime(clock, &now) < 0) _exit(FAILURE);
    return now.tv_sec;
}

int main(int argc, char **argv) {
    uint64_t expires;
    if (getpid() != 1 || argc < 4 || strcmp(argv[2], "--") || argv[3][0] != '/') return FAILURE;
    char *text = argv[1];
    if (!parse_number(&text, 0, &expires) || expires > INT64_MAX / 2) return FAILURE;
    /* The supervisor enforces the exact deadline. This bounds a terminal whose
     * supervisor never comes back. */
    int64_t deadline =
        seconds(CLOCK_MONOTONIC) + (int64_t)expires - seconds(CLOCK_REALTIME);
    /* Block the same-UID shell from reopening PID 1's Docker streams via procfs. */
    if (prctl(PR_SET_DUMPABLE, 0, 0, 0, 0) < 0) return FAILURE;
    close_inherited();
    int flags = fcntl(STDOUT_FILENO, F_GETFL);
    if (flags < 0 || fcntl(STDOUT_FILENO, F_SETFL, flags | O_NONBLOCK) < 0) return FAILURE;
    int terminal = posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC | O_NONBLOCK);
    if (terminal < 0 || grantpt(terminal) || unlockpt(terminal)) return FAILURE;
    const char *name = ptsname(terminal);
    int shell_side = name ? open(name, O_RDWR | O_NOCTTY | O_CLOEXEC) : -1;
    if (shell_side < 0 || ioctl(terminal, TIOCSWINSZ, &window) < 0) return FAILURE;
    sigset_t blocked, prior;
    sigemptyset(&blocked);
    sigaddset(&blocked, SIGCHLD);
    struct sigaction wake = {.sa_handler = wake_parent, .sa_flags = SA_NOCLDSTOP};
    sigemptyset(&wake.sa_mask);
    if (sigaction(SIGCHLD, &wake, NULL) || sigprocmask(SIG_BLOCK, &blocked, &prior)) return FAILURE;
    pid_t shell = fork();
    if (shell < 0) return FAILURE;
    if (shell == 0) {
        if (setsid() >= 0 && ioctl(shell_side, TIOCSCTTY, 0) == 0 &&
            dup2(shell_side, STDIN_FILENO) >= 0 && dup2(shell_side, STDOUT_FILENO) >= 0 &&
            dup2(shell_side, STDERR_FILENO) >= 0 && sigprocmask(SIG_SETMASK, &prior, NULL) == 0)
            execv(argv[3], argv + 3);
        _exit(FAILURE);
    }

    sigset_t wait_mask = prior;
    sigdelset(&wait_mask, SIGCHLD);
    int code = -1, open_output = 1;
    struct pollfd fds[3] = {{STDIN_FILENO, POLLIN, 0}, {terminal, 0, 0}, {STDOUT_FILENO, POLLOUT, 0}};
    for (;;) {
        int status;
        pid_t reaped;
        while ((reaped = waitpid(-1, &status, WNOHANG)) > 0) {
            if (reaped != shell) continue;
            code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
            if (kill(-1, SIGKILL) < 0 && errno != ESRCH) return FAILURE;
            /* Held open until now, so output does not end when a program closes the terminal. */
            close(shell_side);
            /* An exit waits briefly for a supervisor, so its output is not lost. */
            int64_t flush_by = seconds(CLOCK_MONOTONIC) + FLUSH_SECONDS;
            if (deadline > flush_by) deadline = flush_by;
        }
        if (code >= 0) input_size = 0;
        int unsent = compose_next(), paused = backlogged();
        if (code >= 0 && !open_output && synced && !unsent) return code;
        struct timespec timeout = {.tv_sec = deadline - seconds(CLOCK_MONOTONIC)};
        if (timeout.tv_sec <= 0) return code >= 0 ? code : FAILURE;
        fds[1].events = (short)((paused ? 0 : POLLIN) | (input_size ? POLLOUT : 0));
        fds[1].fd = open_output && fds[1].events ? terminal : -1;
        fds[2].fd = unsent ? STDOUT_FILENO : -1;
        if (ppoll(fds, 3, &timeout, &wait_mask) < 0) {
            if (errno == EINTR) continue;
            return FAILURE;
        }
        if (fds[1].revents & POLLOUT) flush_input(terminal);
        if (!paused && fds[1].revents & (POLLIN | POLLHUP | POLLERR))
            open_output = copy_output(terminal);
        if (fds[0].revents && !read_commands(terminal)) fds[0].fd = -1;
        if (input_size && open_output) flush_input(terminal);
        flush_messages();
    }
}
