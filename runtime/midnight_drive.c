/*
 * Driving a Midnight program from a file or a session (MIDNIGHT_DRIVE):
 * command reading, `tick`, `query`, `resource`, `quit`, and dispatch to
 * window commands.
 */

#define _POSIX_C_SOURCE 200809L

#include "midnight_internal.h"

#include <errno.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>

/* The commands of MIDNIGHT_DRIVE, which every program reads. */
static struct {
    /* MIDNIGHT_DRIVE, or NULL. */
    const char *name;
    FILE *file;
    /* The commands have run out. */
    bool done;
    int64_t line;
    char *buf;
    size_t capacity;
    /* The `tick` command being carried out: its text, its line, and how
     * many of its ticks are still to begin and have begun. */
    char *tick_text;
    int64_t tick_line;
    int64_t ticks_left;
    int64_t ticks_run;
    /* MIDNIGHT_DRIVE is `-`: the commands come from standard input, and
     * the program is in a session. */
    bool session;
    /* The program has reached its end. */
    bool ended;
    /* The command being carried out, as written. */
    const char *command;
    /* Where a command refused in a session returns to. */
    jmp_buf refuse;
    /* What the command being carried out has allocated: freed when it is
     * done or refused. */
    void *held[8];
    int held_count;
} drive;

bool mn_drive_is_active(void) { return drive.name != NULL; }
bool mn_drive_is_done(void) { return drive.done; }
bool mn_drive_tick_is_last(void) {
    return drive.tick_text != NULL && drive.ticks_left == 0;
}
int64_t mn_drive_line(void) { return drive.line; }

/* Keeps `memory` until the command being carried out is done or refused,
 * and returns it. */
void *mn_drive_hold(void *memory) {
    if (drive.held_count == (int)(sizeof drive.held / sizeof drive.held[0])) abort();
    drive.held[drive.held_count++] = memory;
    return memory;
}

/* Frees what the command being carried out has held. */
static void drive_release(void) {
    while (drive.held_count > 0) free(drive.held[--drive.held_count]);
}

/* Says a line of a command's text answer: `midnight: drive: ` and it. */
void mn_drive_answer(const char *format, ...) {
    va_list args;
    va_start(args, format);
    char *text = mn_vformat(format, args);
    va_end(args);
    mn_say_text("midnight: drive: %s\n", text);
    free(text);
}

/* Begins the JSON of the answer to `command`, the command on `line` of
 * the file: its name, the command, the line, and Time.tick. */
void mn_drive_answer_begin(MnBuilder *b, const char *command, int64_t line) {
    mn_j_begin(b, "answer");
    mn_j_key(b, "name");
    mn_json_bytes(b, command, (int64_t)strcspn(command, " \t"));
    mn_j_str(b, "command", command);
    mn_j_int(b, "line", line);
    mn_j_int(b, "tick", mn_time.tick);
}

/* Answers a command that has nothing to say but itself. */
void mn_drive_answer_command(const char *text) {
    if (!mn_json_lines) {
        mn_drive_answer("%s", text);
        return;
    }
    MnBuilder b = {0};
    mn_drive_answer_begin(&b, text, drive.line);
    mn_j_say(&b);
}

/* Reports a command that can't be carried out. In a session the command
 * is refused, and the program goes on to the next one; otherwise the
 * program ends. */
_Noreturn void mn_drive_fail(const char *format, ...) {
    va_list args;
    va_start(args, format);
    char *message = mn_vformat(format, args);
    va_end(args);
    if (drive.session) {
        if (mn_json_lines) {
            MnBuilder b = {0};
            mn_j_begin(&b, "refused");
            mn_j_str(&b, "command", drive.command);
            mn_j_int(&b, "line", drive.line);
            mn_j_str(&b, "message", message);
            mn_j_say(&b);
        } else {
            mn_say_text("midnight: drive: refused: %s\n", message);
        }
        free(message);
        drive_release();
        longjmp(drive.refuse, 1);
    }
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "drive_error");
        mn_j_str(&b, "file", drive.name);
        mn_j_int(&b, "line", drive.line);
        mn_j_str(&b, "message", message);
        mn_j_say(&b);
    } else {
        mn_say_text("midnight: drive: %s:%lld: %s\n", drive.name,
                    (long long)drive.line, message);
    }
    mn_leave(1);
}

/* A whole number from 1 to `most`, the whole of `word`, or -1. */
int64_t mn_drive_count(const char *word, int64_t most) {
    int64_t value = 0;
    if (*word == '\0') return -1;
    for (const char *c = word; *c != '\0'; c++) {
        if (*c < '0' || *c > '9') return -1;
        value = value * 10 + (*c - '0');
        if (value > most) return -1;
    }
    return value < 1 ? -1 : value;
}

/* Sets `out` to the whole number from 0 up that is the whole of `word`,
 * or INT64_MAX when it is larger, and returns true; returns false when
 * `word` is not digits. */
bool mn_drive_whole(const char *word, int64_t *out) {
    int64_t value = 0;
    if (*word == '\0') return false;
    for (const char *c = word; *c != '\0'; c++) {
        if (*c < '0' || *c > '9') return false;
        int digit = *c - '0';
        value = value > (INT64_MAX - digit) / 10 ? INT64_MAX : value * 10 + digit;
    }
    *out = value;
    return true;
}

/* The command's words, split at spaces and tabs, in place. Returns how
 * many there are, at most `most`; one more means too many. */
int mn_drive_words(char *text, char **words, int most) {
    int count = 0;
    char *at = text;
    while (*at != '\0') {
        while (*at == ' ' || *at == '\t') *at++ = '\0';
        if (*at == '\0') break;
        if (count == most) return most + 1;
        words[count++] = at;
        while (*at != '\0' && *at != ' ' && *at != '\t') at++;
    }
    return count;
}

/* ---- `query` and `resource` ---- */

/* The most rows an answer to `query` lists. */
#define MN_QUERY_ROWS 100

typedef enum {
    TOKEN_END,
    TOKEN_NAME,
    TOKEN_NUMBER,
    TOKEN_COMMA,
    TOKEN_WITH,
    TOKEN_WITHOUT,
    TOKEN_OPEN,
    TOKEN_CLOSE,
    TOKEN_BAD,
} TokenKind;

typedef struct {
    TokenKind kind;
    const char *at;
    size_t len;
} Token;

/* The next token of a `query` or `resource` line, read as the source
 * reads the same words, spaces and tabs between them skipped. */
static Token next_token(const char **at) {
    const char *c = *at;
    while (*c == ' ' || *c == '\t') c++;
    Token token = {TOKEN_BAD, c, 1};
    if (*c == '\0') {
        token.kind = TOKEN_END;
        token.len = 0;
    } else if (*c == ',') {
        token.kind = TOKEN_COMMA;
    } else if (*c == '[') {
        token.kind = TOKEN_OPEN;
    } else if (*c == ']') {
        token.kind = TOKEN_CLOSE;
    } else if ((*c >= 'a' && *c <= 'z') || (*c >= 'A' && *c <= 'Z') || *c == '_') {
        const char *end = c;
        while ((*end >= 'a' && *end <= 'z') || (*end >= 'A' && *end <= 'Z') ||
               (*end >= '0' && *end <= '9') || *end == '_') {
            end++;
        }
        token.kind = TOKEN_NAME;
        token.len = (size_t)(end - c);
        if (*end == ':' && token.len == 4 && memcmp(c, "with", 4) == 0) {
            token.kind = TOKEN_WITH;
            token.len = 5;
        } else if (*end == ':' && token.len == 7 && memcmp(c, "without", 7) == 0) {
            token.kind = TOKEN_WITHOUT;
            token.len = 8;
        }
    } else if (*c >= '0' && *c <= '9') {
        const char *end = c;
        while (*end >= '0' && *end <= '9') end++;
        token.kind = TOKEN_NUMBER;
        token.len = (size_t)(end - c);
    }
    *at = c + token.len;
    return token;
}

static bool token_is(Token token, const char *word) {
    return token.kind == TOKEN_NAME && strlen(word) == token.len &&
           memcmp(token.at, word, token.len) == 0;
}

/* The component or tag a name names, or MN_NONE. */
static uint32_t component_named(Token token) {
    const MnProgram *program = mn_world.program;
    for (uint32_t i = 0; i < program->component_count; i++) {
        const char *name = program->components[i].name;
        if (strlen(name) == token.len && memcmp(name, token.at, token.len) == 0) {
            return i;
        }
    }
    return MN_NONE;
}

/* `it has` and the names of the program's components and tags, a tag
 * followed by ` (tag)`, or of its resources, in the order the program
 * declares them, or `it has none`; held until the command is done. */
static const char *names_had(bool resources) {
    const MnProgram *program = mn_world.program;
    uint32_t count = resources ? program->resource_count : program->component_count;
    MnBuilder b = {0};
    mn_j_lit(&b, count == 0 ? "it has none" : "it has ");
    for (uint32_t i = 0; i < count; i++) {
        if (i != 0) mn_j_lit(&b, ", ");
        if (resources) {
            mn_j_lit(&b, program->resources[i].name);
        } else {
            mn_j_lit(&b, program->components[i].name);
            if (program->components[i].size == 0) mn_j_lit(&b, " (tag)");
        }
    }
    mn_sb_bytes(&b, "", 1);
    return mn_drive_hold(b.bytes);
}

/* `Time.tick` as `N ticks`. */
static const char *ticks_said(char *out, size_t size) {
    snprintf(out, size, "%lld tick%s", (long long)mn_time.tick,
             mn_time.tick == 1 ? "" : "s");
    return out;
}

/* Carries out `query TERMS [from N]`, `text` the command as written. */
static void drive_query(const char *text) {
    static const char *const unreadable = "`query` takes the terms of an `every`";
    const MnProgram *program = mn_world.program;
    uint32_t most = program->component_count + 1;
    uint32_t *with = mn_drive_hold(mn_calloc(most, sizeof(uint32_t)));
    uint32_t *without = mn_drive_hold(mn_calloc(most, sizeof(uint32_t)));
    uint32_t *terms = mn_drive_hold(mn_calloc(most, sizeof(uint32_t)));
    uint32_t with_count = 0;
    uint32_t without_count = 0;
    uint32_t term_count = 0;
    uint32_t filter_count = 0;
    uint32_t *filters = mn_drive_hold(mn_calloc(most, sizeof(uint32_t)));
    bool entity = false;
    bool seen_with = false;
    bool seen_without = false;
    int64_t from = 0;
    const char *at = text + 5;

    /* Where the line is: before a term or a filter, after a term, at a
     * filter's keyword, after a filter. */
    enum { TERMS, AFTER_TERM, FILTER, AFTER_FILTER } state = TERMS;
    bool in_list = false;
    bool listing_with = false;
    for (;;) {
        Token token = next_token(&at);
        if (state == TERMS) {
            if (token.kind == TOKEN_WITH || token.kind == TOKEN_WITHOUT) {
                if (term_count == 0 && !entity) {
                    mn_drive_fail("query: at least one component or `Entity` comes before "
                                  "`with:` and `without:`");
                }
                state = FILTER;
            } else if (token.kind != TOKEN_NAME) {
                mn_drive_fail("%s", unreadable);
            } else if (token_is(token, "Entity")) {
                if (entity) mn_drive_fail("query: `Entity` appears twice");
                entity = true;
                state = AFTER_TERM;
                continue;
            } else {
                uint32_t id = component_named(token);
                if (id == MN_NONE) {
                    mn_drive_fail("query: `%.*s` is not a component or tag of this program; %s",
                                  (int)token.len, token.at, names_had(false));
                }
                for (uint32_t i = 0; i < with_count; i++) {
                    if (with[i] == id) {
                        mn_drive_fail("query: `%.*s` appears twice", (int)token.len, token.at);
                    }
                }
                if (program->components[id].size == 0) {
                    mn_drive_fail("query: tag `%.*s` can't be a term; filter with `with: %.*s`",
                                  (int)token.len, token.at, (int)token.len, token.at);
                }
                with[with_count++] = id;
                terms[term_count++] = id;
                state = AFTER_TERM;
                continue;
            }
        }
        if (state == FILTER) {
            bool is_with = token.kind == TOKEN_WITH;
            if ((is_with && seen_with) || (!is_with && seen_without)) {
                mn_drive_fail("%s", unreadable);
            }
            if (is_with) {
                seen_with = true;
            } else {
                seen_without = true;
            }
            listing_with = is_with;
            Token name = next_token(&at);
            in_list = name.kind == TOKEN_OPEN;
            if (in_list) name = next_token(&at);
            for (;;) {
                if (name.kind != TOKEN_NAME) mn_drive_fail("%s", unreadable);
                if (token_is(name, "Entity")) mn_drive_fail("query: `Entity` can't be a filter");
                uint32_t id = component_named(name);
                if (id == MN_NONE) {
                    mn_drive_fail("query: `%.*s` is not a component or tag of this program; %s",
                                  (int)name.len, name.at, names_had(false));
                }
                bool twice = false;
                for (uint32_t i = 0; i < with_count; i++) twice = twice || with[i] == id;
                for (uint32_t i = 0; i < without_count; i++) twice = twice || without[i] == id;
                if (twice) mn_drive_fail("query: `%.*s` appears twice", (int)name.len, name.at);
                if (listing_with) {
                    with[with_count++] = id;
                } else {
                    without[without_count++] = id;
                }
                filters[filter_count++] = id;
                if (!in_list) break;
                Token next = next_token(&at);
                if (next.kind == TOKEN_CLOSE) break;
                if (next.kind != TOKEN_COMMA) mn_drive_fail("%s", unreadable);
                name = next_token(&at);
            }
            state = AFTER_FILTER;
            continue;
        }
        if (state == AFTER_TERM || state == AFTER_FILTER) {
            if (token.kind == TOKEN_END) break;
            if (token.kind == TOKEN_COMMA) {
                const char *peek = at;
                TokenKind next = next_token(&peek).kind;
                if (state == AFTER_FILTER && next != TOKEN_WITH && next != TOKEN_WITHOUT) {
                    mn_drive_fail("%s", unreadable);
                }
                state = TERMS;
                continue;
            }
            if (token_is(token, "from")) {
                Token number = next_token(&at);
                if (number.kind != TOKEN_NUMBER) {
                    mn_drive_fail("query: `from` takes a row number from 0 up");
                }
                for (size_t i = 0; i < number.len; i++) {
                    int digit = number.at[i] - '0';
                    from = from > (INT64_MAX - digit) / 10 ? INT64_MAX : from * 10 + digit;
                }
                if (next_token(&at).kind != TOKEN_END) mn_drive_fail("%s", unreadable);
                break;
            }
            mn_drive_fail("%s", unreadable);
        }
    }

    MnQuery query = {with, with_count, without, without_count, NULL, 0, 0, 0};
    mn_query_refresh(&query);
    if (mn_gpu_only && term_count != 0) {
        MnUse *uses = mn_calloc(term_count, sizeof(MnUse));
        for (uint32_t i = 0; i < term_count; i++) uses[i] = (MnUse){terms[i], MN_USE_READ};
        mn_gpu_use(&query, uses, term_count);
        free(uses);
    }
    int64_t count = 0;
    for (uint32_t t = 0; t < query.table_count; t++) count += query.tables[t]->count;
    int64_t listed = from >= count ? 0 : count - from;
    if (listed > MN_QUERY_ROWS) listed = MN_QUERY_ROWS;

    MnBuilder b = {0};
    if (mn_json_lines) {
        mn_drive_answer_begin(&b, text, drive.line);
        mn_j_int(&b, "count", count);
        mn_j_int(&b, "from", from);
        mn_j_key(&b, "rows");
        mn_j_lit(&b, "[");
    } else {
        char ticks[48];
        mn_j_lit(&b, "midnight: drive: ");
        mn_j_lit(&b, text);
        mn_j_lit(&b, ": ");
        mn_j_lit(&b, ticks_said(ticks, sizeof ticks));
        char rows[96];
        int len = snprintf(rows, sizeof rows, ", %lld row%s", (long long)count,
                           count == 1 ? "" : "s");
        if (listed < count && listed == 0) {
            len += snprintf(rows + len, sizeof rows - (size_t)len, ", none from %lld",
                            (long long)from);
        } else if (listed < count) {
            len += snprintf(rows + len, sizeof rows - (size_t)len, ", %lld to %lld",
                            (long long)from, (long long)(from + listed - 1));
        }
        mn_sb_bytes(&b, rows, len);
        mn_j_lit(&b, "\n");
    }
    int64_t row_at = 0;
    for (uint32_t t = 0; t < query.table_count && listed > 0; t++) {
        const MnTable *table = query.tables[t];
        for (uint32_t row = 0; row < table->count && listed > 0; row++, row_at++) {
            if (row_at < from) continue;
            if (mn_json_lines) {
                if (row_at > from) mn_j_lit(&b, ",");
                mn_j_lit(&b, "{\"entity\":");
                mn_json_entity(&b, table->entities[row]);
            } else {
                mn_j_lit(&b, "midnight: drive:   ");
                mn_sb_entity(&b, table->entities[row]);
            }
            for (uint32_t i = 0; i < term_count; i++) {
                const MnComponentInfo *info = &program->components[terms[i]];
                const char *value =
                    (const char *)table->columns[terms[i]] + (size_t)row * info->size;
                if (mn_json_lines) {
                    mn_j_key(&b, info->name);
                    info->json(&b, value);
                } else {
                    mn_j_lit(&b, " ");
                    info->text(&b, value);
                }
            }
            mn_j_lit(&b, mn_json_lines ? "}" : "\n");
            listed--;
        }
    }
    if (mn_json_lines) {
        mn_j_lit(&b, "]");
        mn_j_say(&b);
    } else {
        mn_say(b.bytes, (size_t)b.len);
        free(b.bytes);
    }
    free(query.tables);
}

/* Carries out `resource NAME`, `text` the command as written. */
static void drive_resource(const char *text) {
    static const char *const builtins[] = {"Time", "Window", "View", "Keyboard", "Mouse"};
    const char *at = text + 8;
    Token name = next_token(&at);
    if (name.kind != TOKEN_NAME || next_token(&at).kind != TOKEN_END) {
        mn_drive_fail("`resource` takes the name of a resource");
    }
    for (size_t i = 0; i < sizeof builtins / sizeof builtins[0]; i++) {
        if (token_is(name, builtins[i])) {
            mn_drive_fail("resource: `%s` is built in; `resource` reads the program's own "
                          "resources",
                          builtins[i]);
        }
    }
    const MnProgram *program = mn_world.program;
    const MnResourceInfo *resource = NULL;
    for (uint32_t i = 0; i < program->resource_count && !resource; i++) {
        if (token_is(name, program->resources[i].name)) resource = &program->resources[i];
    }
    if (!resource) {
        mn_drive_fail("resource: `%.*s` is not a resource of this program; %s", (int)name.len,
                      name.at, names_had(true));
    }
    MnBuilder b = {0};
    if (mn_json_lines) {
        mn_drive_answer_begin(&b, text, drive.line);
        mn_j_str(&b, "resource", resource->name);
        mn_j_key(&b, "fields");
        resource->json(&b, resource->data);
        mn_j_say(&b);
        return;
    }
    char ticks[48];
    mn_j_lit(&b, "midnight: drive: ");
    mn_j_lit(&b, text);
    mn_j_lit(&b, ": ");
    mn_j_lit(&b, ticks_said(ticks, sizeof ticks));
    mn_j_lit(&b, ", ");
    resource->text(&b, resource->data);
    mn_j_lit(&b, "\n");
    mn_say(b.bytes, (size_t)b.len);
    free(b.bytes);
}

/* The commands that need an open window. */
static bool window_command_named(const char *name) {
    static const char *const names[] = {"resize", "scale", "close",  "capture", "draws",
                                        "render", "key",   "mouse",  "scroll",  "blur",
                                        "focus"};
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
        if (strcmp(name, names[i]) == 0) return true;
    }
    return false;
}

/* What a command lets the program do next: read the next command, run
 * ticks, or end. */
typedef enum { DRIVE_NEXT, DRIVE_TICKS, DRIVE_QUIT } DriveNext;

/* Answers `tick`, `text` as written, read in a session after the program
 * has ended: no tick ran. */
static void drive_tick_after_end(const char *text) {
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_drive_answer_begin(&b, text, drive.line);
        mn_j_int(&b, "ran", 0);
        mn_j_bool(&b, "ended", true);
        mn_j_say(&b);
    } else {
        mn_drive_answer("%s: the program ended after 0 ticks", text);
    }
}

/* Carries out one command, given without its line break and without the
 * spaces around it. `quit` before the program's end ends the program. */
static DriveNext drive_command(char *text) {
    char *copy = mn_drive_hold(mn_malloc(strlen(text) + 1));
    strcpy(copy, text);
    char *words[5];
    int count = mn_drive_words(copy, words, 4);
    const char *name = words[0];
    DriveNext next = DRIVE_NEXT;
    if (strcmp(name, "tick") == 0) {
        int64_t ticks = 1;
        if (count == 2) ticks = mn_drive_count(words[1], INT64_MAX / 16);
        if (count > 2 || ticks < 1) {
            mn_drive_fail("`tick` takes a number of ticks from 1 up, or nothing");
        }
        if (drive.session && drive.ended) {
            drive_tick_after_end(text);
            return DRIVE_NEXT;
        }
        free(drive.tick_text);
        drive.tick_text = mn_malloc(strlen(text) + 1);
        strcpy(drive.tick_text, text);
        drive.ticks_left = ticks;
        drive.ticks_run = 0;
        drive.tick_line = drive.line;
        next = DRIVE_TICKS;
    } else if (strcmp(name, "quit") == 0) {
        if (count != 1) mn_drive_fail("`quit` takes nothing");
        mn_drive_answer_command(text);
        drive.done = true;
        if (!drive.ended) mn_exit(0);
        next = DRIVE_QUIT;
    } else if (strcmp(name, "query") == 0) {
        drive_query(text);
    } else if (strcmp(name, "resource") == 0) {
        drive_resource(text);
    } else if (window_command_named(name)) {
#ifdef MN_WINDOW
        bool open = mn_window_is_open();
#else
        bool open = false;
#endif
        if (!open && strcmp(name, "capture") == 0) {
            mn_drive_fail("can't capture: no window is open");
        }
        if (!open && strcmp(name, "draws") == 0) {
            mn_drive_fail("can't list the draws: no window is open");
        }
        if (!open) mn_drive_fail("can't `%s`: no window is open", text);
#ifdef MN_WINDOW
        mn_window_command(text, words, count);
#endif
    } else {
        mn_drive_fail("unknown command `%s`", name);
    }
    return next;
}

/* Carries out one command and frees what it held. In a session a command
 * that is refused returns here, having changed nothing, and the program
 * goes on to the next. */
static DriveNext drive_carry_out(char *text) {
    drive.command = text;
    if (drive.session) {
        if (setjmp(drive.refuse) != 0) return DRIVE_NEXT;
    }
    DriveNext next = drive_command(text);
    drive_release();
    return next;
}

/* In a session, says that the program waits for a command: Time.tick,
 * the bytes it has written to standard output, and whether it has
 * ended. */
static void drive_ready(void) {
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_j_begin(&b, "ready");
        mn_j_int(&b, "tick", mn_time.tick);
        mn_j_int(&b, "output_bytes", mn_stdout_bytes);
        mn_j_bool(&b, "ended", drive.ended);
        mn_j_say(&b);
    } else {
        mn_say_text("midnight: drive: ready: %lld tick%s, %lld byte%s out%s\n",
                    (long long)mn_time.tick, mn_time.tick == 1 ? "" : "s",
                    (long long)mn_stdout_bytes, mn_stdout_bytes == 1 ? "" : "s",
                    drive.ended ? ", the program has ended" : "");
    }
}

/* The next command that is not empty or a comment, without the spaces
 * around it, or NULL when the commands have run out. In a session a
 * `ready` line comes before each line is read. */
static char *drive_read(void) {
    for (;;) {
        if (drive.session) drive_ready();
        ssize_t got = getline(&drive.buf, &drive.capacity, drive.file);
        if (got < 0) return NULL;
        drive.line++;
        char *text = drive.buf;
        size_t len = (size_t)got;
        while (len > 0 && (text[len - 1] == '\n' || text[len - 1] == '\r' ||
                           text[len - 1] == ' ' || text[len - 1] == '\t')) {
            len--;
        }
        text[len] = '\0';
        while (*text == ' ' || *text == '\t') text++;
        if (*text != '\0' && *text != '#') return text;
    }
}

/* Opens the file of commands, or takes standard input in a session, the
 * first time a command is wanted. */
static void drive_open(void) {
    if (drive.file) return;
    if (drive.session) {
        drive.file = stdin;
        return;
    }
    drive.file = fopen(drive.name, "r");
    if (!drive.file) {
        if (mn_json_lines) {
            MnBuilder b = {0};
            mn_j_begin(&b, "drive_unopened");
            mn_j_str(&b, "file", drive.name);
            mn_j_str(&b, "message", strerror(errno));
            mn_j_say(&b);
        } else {
            mn_say_text("midnight: drive: can't open %s: %s\n", drive.name,
                        strerror(errno));
        }
        mn_leave(1);
    }
}

/* Reads and carries out commands until one lets ticks run. Returns false
 * when they have run out or `quit` came after the program's end. In a
 * session the end of input before the program's end ends it as `quit`
 * does. */
static bool drive_until_tick(void) {
    if (drive.done) return false;
    drive_open();
    for (;;) {
        char *text = drive_read();
        if (!text) {
            drive.done = true;
            if (drive.session && !drive.ended) mn_exit(0);
            return false;
        }
        DriveNext next = drive_carry_out(text);
        if (next == DRIVE_TICKS) return true;
        if (next == DRIVE_QUIT) return false;
    }
}

/* Answers the `tick` command when its last tick has run, or with the
 * number that ran when the program ended first. */
static void drive_tick_answer(bool ending) {
    if (!drive.tick_text) return;
    if (drive.ticks_left != 0 && !ending) return;
    if (mn_json_lines) {
        MnBuilder b = {0};
        mn_drive_answer_begin(&b, drive.tick_text, drive.tick_line);
        mn_j_int(&b, "ran", drive.ticks_run);
        mn_j_bool(&b, "ended", drive.ticks_left != 0);
        mn_j_say(&b);
    } else if (drive.ticks_left == 0) {
        mn_drive_answer("%s", drive.tick_text);
    } else {
        mn_drive_answer("%s: the program ended after %lld tick%s", drive.tick_text,
                        (long long)drive.ticks_run, drive.ticks_run == 1 ? "" : "s");
    }
    free(drive.tick_text);
    drive.tick_text = NULL;
}

/* Reads MIDNIGHT_DRIVE. */
void mn_drive_start(void) {
    const char *name = getenv("MIDNIGHT_DRIVE");
    if (name && *name != '\0') drive.name = name;
    drive.session = name && strcmp(name, "-") == 0;
}

/* Before a tick begins: carries out commands until one lets it run, unless
 * a `tick` command still has ticks to run or the commands have run out. */
void mn_drive_tick_begin(void) {
    if (drive.name && drive.ticks_left == 0) drive_until_tick();
    if (drive.ticks_left > 0) {
        drive.ticks_left--;
        drive.ticks_run++;
    }
}

/* When a tick has ended: answers its `tick` command if that is done. */
void mn_drive_tick_end(void) {
    drive_tick_answer(false);
}

/* When the program ends: answers a pending `tick` command and carries out
 * the commands up to the next `tick`, or in a session until `quit` or the
 * end of input, answering each `tick` with no tick run. */
void mn_drive_finish(void) {
    drive_tick_answer(true);
    drive.ended = true;
    if (drive.name && !drive.done) drive_until_tick();
    free(drive.tick_text);
    drive.tick_text = NULL;
    free(drive.buf);
    drive.buf = NULL;
    if (drive.file && drive.file != stdin) fclose(drive.file);
    drive.file = NULL;
    drive.done = true;
}
