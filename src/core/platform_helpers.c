#include <sys/ioctl.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <netinet/tcp.h>

#ifndef GSLICER_SYSTEM_DRIVER_DIR
#define GSLICER_SYSTEM_DRIVER_DIR "/usr/local/lib/gslicer/drivers"
#endif

/**
 * Returns the compile-time system plugin directory path for printer drivers.
 */
const char *
gslicer_system_driver_dir (void)
{
    return GSLICER_SYSTEM_DRIVER_DIR;
}

/**
 * Tunes a connected TCP socket for bulk upload streaming.
 *
 * Enables TCP_NODELAY to avoid Nagle + Delayed-ACK stalls on small packets and
 * command boundaries, and optionally bounds SO_SNDBUF so kernel buffering does
 * not mask remote backpressure.
 */
int
gslicer_socket_tune_for_upload (int fd, int send_buf_bytes)
{
    if (fd < 0) {
        return -1;
    }

    int nodelay = 1;
    if (setsockopt (fd, IPPROTO_TCP, TCP_NODELAY, &nodelay, sizeof (nodelay)) != 0) {
        return -1;
    }

    if (send_buf_bytes > 0) {
        (void) setsockopt (fd, SOL_SOCKET, SO_SNDBUF, &send_buf_bytes, sizeof (send_buf_bytes));
    }

    return 0;
}

/**
 * Returns the number of unsent bytes queued in the kernel TCP send buffer,
 * or -1 if querying is unsupported on this platform/socket.
 */
int
gslicer_socket_pending_out_bytes (int fd)
{
    if (fd < 0) {
        return -1;
    }

#ifdef TIOCOUTQ
    int pending = 0;
    if (ioctl (fd, TIOCOUTQ, &pending) == 0 && pending >= 0) {
        return pending;
    }
#endif

    return -1;
}
