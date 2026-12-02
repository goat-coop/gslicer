namespace GSlicer {
    [CCode (cname = "gslicer_system_driver_dir")]
    public extern unowned string system_driver_dir();

    [CCode (cname = "gslicer_socket_tune_for_upload")]
    public extern int socket_tune_for_upload(int fd, int send_buf_bytes);

    [CCode (cname = "gslicer_socket_pending_out_bytes")]
    public extern int socket_pending_out_bytes(int fd);

    /**
     * Non-blocking delay helper that yields control back to the GLib MainLoop.
     */
    public async void delay_ms_async(uint ms, GLib.Cancellable? cancellable = null) {
        if (cancellable != null && cancellable.is_cancelled()) {
            return;
        }
        GLib.Timeout.add(ms, () => {
            delay_ms_async.callback();
            return false;
        });
        yield;
    }

    /**
     * Waits non-blockingly until the kernel TCP send queue drains to zero bytes
     * (or max_wait_ms elapses) before sending a trailing protocol control frame.
     */
    public async void wait_socket_drain_async(GLib.Socket socket, uint max_wait_ms = 15000, GLib.Cancellable? cancellable = null) {
        int64 deadline = GLib.get_monotonic_time() + ((int64) max_wait_ms * 1000);
        while (true) {
            if (cancellable != null && cancellable.is_cancelled()) {
                return;
            }
            int pending = socket_pending_out_bytes(socket.fd);
            if (pending <= 0) {
                return;
            }
            if (GLib.get_monotonic_time() >= deadline) {
                return;
            }
            yield delay_ms_async(5, cancellable);
        }
    }
}
