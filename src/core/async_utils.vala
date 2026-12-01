namespace GSlicer {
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
}
