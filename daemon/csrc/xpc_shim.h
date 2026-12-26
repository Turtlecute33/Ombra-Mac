/* The XPC listener of the daemon (DESIGN §7.2). src/ipc.rs has the same declarations in Rust. */
#ifndef OMBRA_XPC_SHIM_H
#define OMBRA_XPC_SHIM_H

#include <dispatch/dispatch.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>
#include <xpc/xpc.h>

/* Runs on the queue of the listener. user is the effective user ID of the peer, which owns the console at this moment (DESIGN
   §7.3). json has length bytes and a NUL, and is valid only during the call. The callee must give reply to ombra_xpc_reply
   exactly one time, from any thread. */
typedef void (*ombra_message_fn)(void *ctx, uid_t user, const char *json, size_t length, xpc_object_t reply);

/* Runs on the queue of the listener if launchd or libxpc ends the active listener. No app can come in after this call. */
typedef void (*ombra_invalid_fn)(void *ctx);

/* Returns 0, or the error of the pin call. The listener is not active after an error.
   console: the path whose owner may talk to us, "/dev/console". A test gives another path.
   queue: a serial queue. The queue and ctx must live until the process ends. A second call returns EALREADY. */
int ombra_xpc_listen(const char *name, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                     ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx);

/* The part of ombra_xpc_listen that does not need launchd. The tests give it an anonymous listener on the same queue.
   listener must be inactive. This call takes it, also after an error. */
int ombra_xpc_serve(xpc_connection_t listener, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                    ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx);

/* Sends and releases, exactly one time. The first reply registers the peer for pushes: the first request is "hello".
   If the peer is closed or does not own the console now, the reply is only released. */
void ombra_xpc_reply(xpc_object_t reply, const char *json);

/* To each peer that got a reply and still owns the console. Any thread can call it. Before the listener it does nothing. */
void ombra_xpc_push(const char *json);

#endif
