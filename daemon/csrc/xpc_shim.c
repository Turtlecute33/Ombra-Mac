/* The XPC listener of the daemon (DESIGN §7.2, §7.3). It checks who the peer is and the size of a message. It does not read
   the JSON. The pin comes first: libxpc drops each message of a program that is not our app (MP-24). */
#include "xpc_shim.h"

#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/IOMessage.h>
#include <SystemConfiguration/SystemConfiguration.h>
#include <errno.h>
#include <net/if.h>
#include <net/if_dl.h>
#include <net/if_utun.h>
#include <net/route.h>
#include <netinet/in.h>
#include <netinet6/in6_var.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <sys/kern_control.h>
#include <sys/queue.h>
#include <sys/socket.h>
#include <sys/sockio.h>
#include <sys/stat.h>
#include <unistd.h>

/* ---- SDK numbers: each module that writes a number by hand adds its lines here. ----
   The numbers, sizes and offsets that Rust writes by hand, against the SDK (DESIGN §5.1, SM-16). A wrong number here stops
   the build. A compile-time assert or a unit test of the Rust file finds a different number there. */
/* sys/mod.rs */
_Static_assert(sizeof(struct sockaddr_in) == 16 && offsetof(struct sockaddr_in, sin_addr) == 4, "sockaddr_in");
_Static_assert(offsetof(struct sockaddr_in, sin_family) == 1 && offsetof(struct sockaddr_in, sin_port) == 2, "sockaddr_in");
_Static_assert(sizeof(struct sockaddr_in6) == 28 && offsetof(struct sockaddr_in6, sin6_addr) == 8, "sockaddr_in6");
_Static_assert(offsetof(struct sockaddr_in6, sin6_family) == 1 && offsetof(struct sockaddr_in6, sin6_port) == 2, "sockaddr_in6");
/* sys/utun.rs */
_Static_assert(SIOCSIFMTU == 0x80206934, "SIOCSIFMTU");
_Static_assert(SIOCAIFADDR == 0x8040691a, "SIOCAIFADDR");
_Static_assert(SIOCAIFADDR_IN6 == 0x8080691a, "SIOCAIFADDR_IN6");
_Static_assert(CTLIOCGINFO == 0xc0644e03, "CTLIOCGINFO");
_Static_assert(UTUN_OPT_IFNAME == 2 && UTUN_OPT_MAX_PENDING_PACKETS == 16, "utun options");
_Static_assert(IN6_IFF_NODAD == 0x20, "IN6_IFF_NODAD");
_Static_assert(AF_INET == 2 && AF_INET6 == 30 && AF_SYSTEM == 32 && AF_SYS_CONTROL == 2 && SYSPROTO_CONTROL == 2, "families");
_Static_assert(IFNAMSIZ == 16 && sizeof(struct sockaddr) == 16, "IFNAMSIZ, sockaddr");
_Static_assert(sizeof(struct ifreq) == 32 && offsetof(struct ifreq, ifr_mtu) == 16, "ifreq");
_Static_assert(sizeof(((struct ifreq *)0)->ifr_mtu) == 4, "ifr_mtu");
_Static_assert(sizeof(struct ifaliasreq) == 64 && offsetof(struct ifaliasreq, ifra_mask) == 48, "ifaliasreq");
_Static_assert(sizeof(struct in6_aliasreq) == 128, "in6_aliasreq");
_Static_assert(offsetof(struct in6_aliasreq, ifra_addr) == 16 && offsetof(struct in6_aliasreq, ifra_dstaddr) == 44, "in6_aliasreq");
_Static_assert(offsetof(struct in6_aliasreq, ifra_prefixmask) == 72 && offsetof(struct in6_aliasreq, ifra_flags) == 100, "in6_aliasreq");
_Static_assert(offsetof(struct in6_aliasreq, ifra_lifetime) == 104 && sizeof(struct in6_addrlifetime) == 24, "in6_aliasreq");
_Static_assert(offsetof(struct in6_addrlifetime, ia6t_vltime) == 16, "in6_addrlifetime");
_Static_assert(sizeof(struct ctl_info) == 100 && offsetof(struct ctl_info, ctl_name) == 4, "ctl_info");
_Static_assert(sizeof(struct sockaddr_ctl) == 32 && offsetof(struct sockaddr_ctl, sc_unit) == 8, "sockaddr_ctl");
/* sys/route.rs */
_Static_assert(RTM_VERSION == 5 && RTM_ADD == 1 && RTM_DELETE == 2 && RTM_GET == 4, "RTM");
_Static_assert(AF_LINK == 18 && RTAX_MAX == 8, "AF_LINK, RTAX_MAX");
_Static_assert(sizeof(struct rt_msghdr) == 92, "rt_msghdr");
_Static_assert(offsetof(struct rt_msghdr, rtm_version) == 2 && offsetof(struct rt_msghdr, rtm_type) == 3, "rt_msghdr");
_Static_assert(offsetof(struct rt_msghdr, rtm_index) == 4 && offsetof(struct rt_msghdr, rtm_flags) == 8, "rt_msghdr");
_Static_assert(offsetof(struct rt_msghdr, rtm_addrs) == 12 && offsetof(struct rt_msghdr, rtm_pid) == 16, "rt_msghdr");
_Static_assert(offsetof(struct rt_msghdr, rtm_seq) == 20, "rt_msghdr");
_Static_assert(sizeof(struct sockaddr_dl) == 20 && offsetof(struct sockaddr_dl, sdl_index) == 2, "sockaddr_dl");
/* sys/power.rs */
_Static_assert(kIOMessageCanSystemSleep == 0xe0000270 && kIOMessageSystemWillSleep == 0xe0000280, "sleep messages");
_Static_assert(kIOMessageSystemHasPoweredOn == 0xe0000300, "wake message");
_Static_assert(sizeof(io_connect_t) == 4 && sizeof(io_object_t) == 4 && sizeof(IONotificationPortRef) == 8, "IOKit types");
_Static_assert(sizeof(intptr_t) == 8, "intptr_t");
/* sys/cf.rs */
_Static_assert(kCFStringEncodingUTF8 == 0x08000100 && kCFNumberSInt64Type == 4 && kSCStatusNoKey == 1004, "CF, SC constants");
_Static_assert(sizeof(CFIndex) == 8 && sizeof(CFRange) == 16 && offsetof(CFRange, length) == 8, "CFIndex, CFRange");
_Static_assert(sizeof(Boolean) == 1 && sizeof(CFStringEncoding) == 4 && sizeof(CFNumberType) == 8, "CF types");
_Static_assert(sizeof(CFTypeID) == 8 && sizeof(CFOptionFlags) == 8, "CF types");
_Static_assert(sizeof(SCDynamicStoreContext) == 40 && offsetof(SCDynamicStoreContext, info) == 8, "SCDynamicStoreContext");
_Static_assert(DISPATCH_TIME_NOW == 0 && sizeof(dispatch_time_t) == 8, "dispatch_time");
/* files.rs */
_Static_assert(SEEK_SET == 0, "SEEK_SET");
/* ---- End of the SDK numbers. ---- */

#define MAX_MESSAGE 4096 /* DESIGN §7.6. protocol.rs has the same number. */

struct peer {
    LIST_ENTRY(peer) entry;
    xpc_connection_t connection; /* One reference. */
    bool registered;             /* It got a reply, so it gets the pushes. */
};

/* The one listener. queue is set last, before the listener is active. Only blocks and handlers on this serial queue use
   the list. So no lock is necessary, and no peer goes away while a function below uses it. */
static struct {
    _Atomic(dispatch_queue_t) queue;
    LIST_HEAD(, peer) peers;
    xpc_object_t requirement;
    const char *console;
    ombra_message_fn on_message;
    ombra_invalid_fn on_invalid;
    void *ctx;
} server;

/* False also if the path cannot be read. The path is read each time, because the owner changes with the user. */
static bool owns_console(xpc_connection_t connection) {
    struct stat console;
    return stat(server.console, &console) == 0 && console.st_uid == xpc_connection_get_euid(connection);
}

/* The handler of the connection gets one more event. It finds no peer then. */
static void close_peer(struct peer *peer) {
    LIST_REMOVE(peer, entry);
    xpc_connection_cancel(peer->connection);
    xpc_release(peer->connection);
    free(peer);
}

/* The open peer of a connection. It is the only way to a peer, and it closes a peer that does not own the console (PI-8). */
static struct peer *checked_peer(xpc_connection_t connection) {
    struct peer *peer;
    LIST_FOREACH(peer, &server.peers, entry) {
        if (peer->connection == connection) break;
    }
    if (peer && !owns_console(connection)) {
        close_peer(peer);
        return NULL;
    }
    return peer;
}

/* The three rules of DESIGN §7.2 (PI-10). */
static void on_event(xpc_connection_t connection, xpc_object_t event) {
    struct peer *peer = checked_peer(connection);
    if (!peer) return;
    if (xpc_get_type(event) != XPC_TYPE_DICTIONARY) {
        close_peer(peer);
        return;
    }
    xpc_object_t reply = xpc_dictionary_create_reply(event);
    if (!reply) return; /* The sender wants no reply. A send with NULL would end the process. */
    xpc_object_t text = xpc_dictionary_get_value(event, "m");
    size_t length = text ? xpc_string_get_length(text) : 0; /* 0 also if it is not a string. */
    if (length == 0 || length > MAX_MESSAGE) {
        ombra_xpc_reply(reply, "{\"error\":\"other\"}");
        return;
    }
    server.on_message(server.ctx, xpc_connection_get_euid(connection), xpc_string_get_string_ptr(text), length, reply);
}

static void on_new_peer(xpc_connection_t connection) {
    struct peer *peer = calloc(1, sizeof *peer);
    if (!peer || !owns_console(connection) ||
        xpc_connection_set_peer_lightweight_code_requirement(connection, server.requirement) != 0) {
        free(peer);
        xpc_connection_cancel(connection);
        return;
    }
    peer->connection = xpc_retain(connection);
    LIST_INSERT_HEAD(&server.peers, peer, entry);
    /* A new peer does not have the queue of the listener. */
    xpc_connection_set_target_queue(connection, atomic_load(&server.queue));
    xpc_connection_set_event_handler(connection, ^(xpc_object_t event) {
        on_event(connection, event);
    });
    xpc_connection_activate(connection);
}

int ombra_xpc_serve(xpc_connection_t listener, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                    ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx) {
    static atomic_flag started = ATOMIC_FLAG_INIT;
    if (atomic_flag_test_and_set(&started)) return EALREADY;
    server.requirement = xpc_dictionary_create_empty();
    xpc_dictionary_set_data(server.requirement, "cdhash", cdhash, 20);
    server.console = strdup(console); /* NULL without memory: then no peer owns the console. */
    server.on_message = on_message;
    server.on_invalid = on_invalid;
    server.ctx = ctx;
    xpc_connection_set_event_handler(listener, ^(xpc_object_t event) {
        if (xpc_get_type(event) == XPC_TYPE_CONNECTION) {
            on_new_peer(event);
        } else if (event == XPC_ERROR_CONNECTION_INVALID) {
            server.on_invalid(server.ctx);
        }
    });
    int error = xpc_connection_set_peer_lightweight_code_requirement(listener, server.requirement);
    if (error != 0) {
        /* Without the pin, the listener would accept each program (MP-25). So it is never active. There is no release:
           it is not permitted for an inactive connection. */
        xpc_connection_cancel(listener);
        return error;
    }
    atomic_store(&server.queue, queue);
    xpc_connection_activate(listener);
    return 0;
}

int ombra_xpc_listen(const char *name, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                     ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx) {
    xpc_connection_t listener = xpc_connection_create_mach_service(name, queue, XPC_CONNECTION_MACH_SERVICE_LISTENER);
    return ombra_xpc_serve(listener, cdhash, console, queue, on_message, on_invalid, ctx);
}

void ombra_xpc_reply(xpc_object_t reply, const char *json) {
    xpc_dictionary_set_string(reply, "m", json);
    dispatch_async(atomic_load(&server.queue), ^{
        /* The reply holds a reference to its connection, so the address cannot belong to a newer peer. */
        struct peer *peer = checked_peer(xpc_dictionary_get_remote_connection(reply));
        if (peer) {
            xpc_connection_send_message(peer->connection, reply);
            peer->registered = true;
        }
        xpc_release(reply);
    });
}

void ombra_xpc_push(const char *json) {
    dispatch_queue_t queue = atomic_load(&server.queue);
    if (!queue) return;
    xpc_object_t message = xpc_dictionary_create_empty();
    xpc_dictionary_set_string(message, "m", json);
    dispatch_async(queue, ^{
        struct peer *peer, *next;
        LIST_FOREACH_SAFE(peer, &server.peers, entry, next) {
            if (peer->registered && checked_peer(peer->connection)) xpc_connection_send_message(peer->connection, message);
        }
        xpc_release(message);
    });
}
