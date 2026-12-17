// The C interface of rust/mobile/src/ios.rs.
#ifndef WE1SS_RUST_H
#define WE1SS_RUST_H

/// The answer is allocated with strdup; Rust frees it.
typedef char *(*we1ss_ask)(const char *question, const char *args);
typedef void (*we1ss_event)(const char *name, const char *data);

char *we1ss_init(we1ss_ask ask, we1ss_event event, const char *setup);
char *we1ss_call(const char *command, const char *args);
void we1ss_free(char *answer);

#endif
