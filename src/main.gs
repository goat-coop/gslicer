[indent=4]

uses GLib
uses Gtk

namespace GSlicer

    /**
     * Main GTK4 application for GSlicer.
     */
    class App : Gtk.Application

        construct()
            Object(
                application_id: "org.gslicer.GSlicer",
                flags: ApplicationFlags.DEFAULT_FLAGS)

        def override activate()
            var win = new Gtk.ApplicationWindow(self)
            win.title = "GSlicer"
            win.set_default_size(960, 640)
            win.present()


init : int
    var i = 1
    while i < args.length
        if args[i] == "--version" or args[i] == "-V"
            print("gslicer 0.1.0")
            return 0
        i++
    var app = new GSlicer.App()
    return app.run(args)
