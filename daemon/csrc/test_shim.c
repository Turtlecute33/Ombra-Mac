/* Tests the contract of the shim in one process, without root and without launchd (DESIGN §7.2, §14.1, PI-8, PI-10). A test in
   src/ipc.rs compiles this file and runs each case in its own process. Without an argument, it prints the names of the
   cases. It includes the shim, so that a test can see the list of peers and put a fault into the pin call. */
#include <stdio.h>
#include <unistd.h>
#include <xpc/xpc.h>

/* The number of the pin call that gets a requirement which macOS refuses. 1 is the call for the listener. */
static int wrong_pin_call;
static int pin_calls;

static int pin(xpc_connection_t connection, xpc_object_t requirement) {
    if (++pin_calls == wrong_pin_call) {
        requirement = xpc_dictionary_create_empty();
        xpc_dictionary_set_int64(requirement, "no-such-key", 1);
    }
    return xpc_connection_set_peer_lightweight_code_requirement(connection, requirement);
}
#define xpc_connection_set_peer_lightweight_code_requirement pin

/* Root in place of the real user of each peer: this process cannot start a peer of another user. */
static bool peers_are_root;

static uid_t user_of(xpc_connection_t connection) {
    return peers_are_root ? 0 : xpc_connection_get_euid(connection);
}
#define xpc_connection_get_euid user_of
#include "xpc_shim.c"

/* The test of protocol.rs has the same number (DESIGN §7.6). */
_Static_assert(MAX_MESSAGE == 4096, "MAX_MESSAGE");

/* In libSystem, but not in the SDK. 5 is CS_OPS_CDHASH. */
int csops(pid_t process, unsigned int operation, void *data, size_t size);

#define OK "{\"ok\":true}"
#define OTHER "{\"error\":\"other\"}"
#define HELLO "{\"cmd\":\"hello\"}"
#define CLOSED "closed" /* The client got an error and no message. */
#define CHECK(condition) check(condition, #condition, __LINE__)

static void check(bool condition, const char *text, int line) {
    if (condition) return;
    fprintf(stderr, "line %d: %s\n", line, text);
    exit(1);
}

/* ---- The server: it stands for src/ipc.rs. ---- */
static const char *console; /* A link. So a test can change the owner that stat finds. */
static dispatch_queue_t events;
static int requests; /* The calls of on_message. */
static char request[MAX_MESSAGE + 1];
static uid_t request_user;
static bool hold; /* on_message keeps the reply in held and signals is_held. Else it answers OK from another thread. */
static xpc_object_t held;
static dispatch_semaphore_t is_held;
static bool can_end; /* The case expects a call of on_invalid. */
static dispatch_semaphore_t has_ended;

static void on_message(void *ctx, uid_t user, const char *json, size_t length, xpc_object_t reply) {
    CHECK(ctx == &requests);
    CHECK(length > 0 && length <= MAX_MESSAGE && strlen(json) == length);
    dispatch_assert_queue(events);
    requests++;
    request_user = user;
    memcpy(request, json, length + 1);
    if (hold) {
        held = reply;
        dispatch_semaphore_signal(is_held);
    } else {
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
            ombra_xpc_reply(reply, OK);
        });
    }
}

static void on_invalid(void *ctx) {
    CHECK(ctx == &requests);
    dispatch_assert_queue(events);
    CHECK(can_end);
    dispatch_semaphore_signal(has_ended);
}

/* The console path now belongs to us, or to root. */
static void set_owner(bool ours) {
    char next[1024];
    snprintf(next, sizeof next, "%s.next", console);
    CHECK(symlink(ours ? "." : "/var/root", next) == 0 && rename(next, console) == 0);
}

static xpc_connection_t listener;
static xpc_endpoint_t endpoint;

static int start(void) {
    uint8_t cdhash[20];
    CHECK(csops(getpid(), 5, cdhash, sizeof cdhash) == 0);
    listener = xpc_connection_create(NULL, events);
    int error = ombra_xpc_serve(listener, cdhash, console, events, on_message, on_invalid, &requests);
    endpoint = xpc_endpoint_create(listener);
    return error;
}

/* Waits until the queue has done all its work, and gives the number of open peers. */
static int peers(void) {
    __block int count = 0;
    dispatch_sync(events, ^{
        struct peer *peer;
        LIST_FOREACH(peer, &server.peers, entry) count++;
    });
    return count;
}

static void wait_for_peers(int count) {
    while (peers() != count) usleep(1000); /* alarm() in main ends an endless wait. */
}

/* ---- The client: it stands for the app. ---- */
struct client {
    xpc_connection_t connection;
    dispatch_semaphore_t arrived;
    const char *event; /* The last push, or CLOSED. */
    int event_count;
};

static const char *text_of(xpc_object_t message) {
    if (xpc_get_type(message) != XPC_TYPE_DICTIONARY) return CLOSED;
    const char *text = xpc_dictionary_get_string(message, "m");
    return text ? strdup(text) : "no m";
}

static struct client *connect_client(void) {
    struct client *client = calloc(1, sizeof *client);
    client->connection = xpc_connection_create_from_endpoint(endpoint);
    client->arrived = dispatch_semaphore_create(0);
    xpc_connection_set_event_handler(client->connection, ^(xpc_object_t event) {
        client->event = text_of(event);
        client->event_count++;
        dispatch_semaphore_signal(client->arrived);
    });
    xpc_connection_activate(client->connection);
    return client;
}

static bool next_event_is(struct client *client, const char *text) {
    dispatch_semaphore_wait(client->arrived, DISPATCH_TIME_FOREVER);
    if (strcmp(client->event, text) != 0) fprintf(stderr, "event: %s\n", client->event);
    return strcmp(client->event, text) == 0;
}

/* Sends a dictionary with this value for "m", or without "m" for NULL. True if the reply is the text. */
static bool reply_to_value_is(struct client *client, xpc_object_t value, const char *text) {
    xpc_object_t message = xpc_dictionary_create_empty();
    if (value) xpc_dictionary_set_value(message, "m", value);
    const char *reply = text_of(xpc_connection_send_message_with_reply_sync(client->connection, message));
    if (strcmp(reply, text) != 0) fprintf(stderr, "reply: %s\n", reply);
    return strcmp(reply, text) == 0;
}

static bool reply_is(struct client *client, const char *request_text, const char *text) {
    return reply_to_value_is(client, xpc_string_create(request_text), text);
}

/* Sends a request, does not wait for its reply, and returns when the server has the request. */
static void send_and_hold(struct client *client) {
    hold = true;
    xpc_object_t message = xpc_dictionary_create_empty();
    xpc_dictionary_set_string(message, "m", HELLO);
    xpc_connection_send_message_with_reply(client->connection, message, NULL, ^(xpc_object_t reply) {
        client->event = text_of(reply);
        dispatch_semaphore_signal(client->arrived);
    });
    dispatch_semaphore_wait(is_held, DISPATCH_TIME_FOREVER);
    hold = false;
}

/* ---- The cases. ---- */
static void hello_gets_a_reply_and_then_the_pushes(void) {
    ombra_xpc_push("before the listener");
    CHECK(start() == 0);
    struct client *client = connect_client(), *silent = connect_client();
    xpc_object_t message = xpc_dictionary_create_empty();
    xpc_connection_send_message(silent->connection, message);
    wait_for_peers(1);
    ombra_xpc_push("before hello");
    CHECK(reply_is(client, HELLO, OK));
    CHECK(requests == 1 && strcmp(request, HELLO) == 0);
    ombra_xpc_push("one");
    CHECK(next_event_is(client, "one"));
    ombra_xpc_push("two");
    CHECK(next_event_is(client, "two"));
    CHECK(reply_is(silent, HELLO, OK));
    ombra_xpc_push("three");
    CHECK(next_event_is(client, "three") && next_event_is(silent, "three"));
    CHECK(client->event_count == 3 && silent->event_count == 1);
    CHECK(peers() == 2);
}

/* Control compares it with the user who logged in (DESIGN §7.3). */
static void the_user_of_the_peer_arrives(void) {
    CHECK(start() == 0);
    CHECK(reply_is(connect_client(), HELLO, OK));
    CHECK(geteuid() != 0 && request_user == geteuid());
    peers_are_root = true;
    set_owner(false);
    CHECK(reply_is(connect_client(), HELLO, OK));
    CHECK(requests == 2 && request_user == 0);
}

static void a_message_without_a_reply_context_is_dropped(void) {
    CHECK(start() == 0);
    struct client *client = connect_client();
    xpc_object_t message = xpc_dictionary_create_empty();
    xpc_dictionary_set_string(message, "m", "no reply wanted");
    for (int i = 0; i < 100; i++) xpc_connection_send_message(client->connection, message);
    CHECK(reply_is(client, HELLO, OK));
    CHECK(requests == 1 && strcmp(request, HELLO) == 0);
}

static void a_wrong_m_gets_the_error_other(void) {
    CHECK(start() == 0);
    struct client *client = connect_client();
    char text[MAX_MESSAGE + 2];
    memset(text, 'x', sizeof text);
    text[MAX_MESSAGE + 1] = 0;
    CHECK(reply_to_value_is(client, NULL, OTHER));
    CHECK(reply_to_value_is(client, xpc_int64_create(7), OTHER));
    CHECK(reply_to_value_is(client, xpc_data_create(text, 10), OTHER));
    CHECK(reply_is(client, "", OTHER));
    CHECK(reply_is(client, text, OTHER)); /* 4097 bytes */
    CHECK(requests == 0);
    text[MAX_MESSAGE] = 0;
    CHECK(reply_is(client, text, OK));
    CHECK(requests == 1 && strcmp(request, text) == 0);
}

static void a_pin_error_of_the_listener_stops_the_start(void) {
    wrong_pin_call = 1;
    CHECK(start() == EINVAL);
    struct client *client = connect_client();
    xpc_object_t message = xpc_dictionary_create_empty();
    xpc_dictionary_set_string(message, "m", HELLO);
    xpc_connection_send_message_with_reply(client->connection, message, NULL, ^(xpc_object_t reply) {
        client->event = text_of(reply);
        dispatch_semaphore_signal(client->arrived);
    });
    /* No answer comes from an inactive listener, so only a limit can end this wait. An active one answers in some ms. */
    dispatch_semaphore_wait(client->arrived, dispatch_time(DISPATCH_TIME_NOW, 300 * NSEC_PER_MSEC));
    CHECK(client->event == NULL || strcmp(client->event, CLOSED) == 0);
    CHECK(requests == 0 && peers() == 0);
    ombra_xpc_push("after the error");
}

/* The name is never looked up, because the listener does not become active. */
static void a_pin_error_of_the_mach_service_is_returned(void) {
    wrong_pin_call = 1;
    uint8_t cdhash[20] = {0};
    CHECK(ombra_xpc_listen("app.ombra.mac.test", cdhash, console, events, on_message, on_invalid, &requests) == EINVAL);
    CHECK(start() == EALREADY);
}

static void an_error_of_the_listener_is_reported(void) {
    CHECK(start() == 0);
    CHECK(reply_is(connect_client(), HELLO, OK));
    can_end = true;
    xpc_connection_cancel(listener);
    dispatch_semaphore_wait(has_ended, DISPATCH_TIME_FOREVER);
}

/* As in a daemon whose plist does not have the name. */
static void a_name_that_launchd_does_not_know_is_reported(void) {
    can_end = true;
    uint8_t cdhash[20] = {0};
    CHECK(ombra_xpc_listen("app.ombra.mac.test.absent", cdhash, console, events, on_message, on_invalid, &requests) == 0);
    dispatch_semaphore_wait(has_ended, DISPATCH_TIME_FOREVER);
}

static void a_pin_error_of_a_peer_closes_that_peer(void) {
    wrong_pin_call = 2;
    CHECK(start() == 0);
    CHECK(reply_is(connect_client(), HELLO, CLOSED));
    CHECK(requests == 0 && peers() == 0);
    CHECK(reply_is(connect_client(), HELLO, OK));
}

static void another_program_does_not_pass_the_pin(void) {
    uint8_t cdhash[20] = {1, 2, 3};
    listener = xpc_connection_create(NULL, events);
    CHECK(ombra_xpc_serve(listener, cdhash, console, events, on_message, on_invalid, &requests) == 0);
    endpoint = xpc_endpoint_create(listener);
    CHECK(reply_is(connect_client(), HELLO, CLOSED));
    CHECK(requests == 0 && peers() == 0);
}

static void a_user_without_the_console_gets_no_connection(void) {
    set_owner(false);
    CHECK(start() == 0);
    CHECK(reply_is(connect_client(), HELLO, CLOSED));
    CHECK(unlink(console) == 0);
    CHECK(reply_is(connect_client(), HELLO, CLOSED)); /* The owner is not known. */
    CHECK(requests == 0 && peers() == 0);
    CHECK(pin_calls == 1); /* The shim refused both already as new peers. */
    set_owner(true);
    CHECK(reply_is(connect_client(), HELLO, OK));
}

static void an_owner_change_before_a_push_closes_the_peer(void) {
    CHECK(start() == 0);
    struct client *client = connect_client(), *second = connect_client();
    CHECK(reply_is(client, HELLO, OK) && reply_is(second, HELLO, OK));
    set_owner(false);
    ombra_xpc_push("secret");
    CHECK(next_event_is(client, CLOSED) && next_event_is(second, CLOSED));
    CHECK(peers() == 0);
    set_owner(true);
    CHECK(reply_is(connect_client(), HELLO, OK));
}

static void an_owner_change_before_a_message_or_a_reply_closes_the_peer(void) {
    CHECK(start() == 0);
    struct client *client = connect_client();
    CHECK(reply_is(client, HELLO, OK));
    set_owner(false);
    CHECK(reply_is(client, HELLO, CLOSED));
    CHECK(requests == 1 && peers() == 0);
    set_owner(true);
    client = connect_client();
    send_and_hold(client);
    set_owner(false);
    ombra_xpc_reply(held, "secret");
    CHECK(next_event_is(client, CLOSED));
    CHECK(peers() == 0);
}

static void a_peer_can_go_away_before_its_reply(void) {
    CHECK(start() == 0);
    struct client *stays = connect_client();
    CHECK(reply_is(stays, HELLO, OK));
    for (int i = 0; i < 200; i++) {
        struct client *client = connect_client();
        send_and_hold(client);
        xpc_connection_cancel(client->connection);
        /* In each second round, the reply and the push race with the end of the peer. */
        if (i % 2) wait_for_peers(1);
        ombra_xpc_reply(held, OK);
        ombra_xpc_push("still here");
        CHECK(next_event_is(stays, "still here"));
        wait_for_peers(1);
    }
    CHECK(reply_is(stays, HELLO, OK));
}

static const struct {
    const char *name;
    void (*run)(void);
} cases[] = {
#define CASE(name) {#name, name}
    CASE(hello_gets_a_reply_and_then_the_pushes),
    CASE(the_user_of_the_peer_arrives),
    CASE(a_message_without_a_reply_context_is_dropped),
    CASE(a_wrong_m_gets_the_error_other),
    CASE(a_pin_error_of_the_listener_stops_the_start),
    CASE(a_pin_error_of_the_mach_service_is_returned),
    CASE(an_error_of_the_listener_is_reported),
    CASE(a_name_that_launchd_does_not_know_is_reported),
    CASE(a_pin_error_of_a_peer_closes_that_peer),
    CASE(another_program_does_not_pass_the_pin),
    CASE(a_user_without_the_console_gets_no_connection),
    CASE(an_owner_change_before_a_push_closes_the_peer),
    CASE(an_owner_change_before_a_message_or_a_reply_closes_the_peer),
    CASE(a_peer_can_go_away_before_its_reply),
};

/* Arguments: the name of a case and a path that is free, for the console link. */
int main(int count, char **arguments) {
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        if (count < 3) {
            puts(cases[i].name);
        } else if (strcmp(cases[i].name, arguments[1]) == 0) {
            alarm(20);
            console = arguments[2];
            events = dispatch_queue_create("test", DISPATCH_QUEUE_SERIAL);
            is_held = dispatch_semaphore_create(0);
            has_ended = dispatch_semaphore_create(0);
            set_owner(true);
            cases[i].run();
            return 0;
        }
    }
    return count < 3 ? 0 : 2;
}
