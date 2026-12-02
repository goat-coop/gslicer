project(
    'gslicer',
    ['c', 'vala'],
    version: '0.1.0',
    meson_version: '>= 0.60.0',
)

gnome = import('gnome')
cc = meson.get_compiler('c')
m_dep = cc.find_library('m', required: false)

glib_dep = dependency('glib-2.0')
gobject_dep = dependency('gobject-2.0')
gio_dep = dependency('gio-2.0')
gee_dep = dependency('gee-0.8')
gmodule_dep = dependency('gmodule-2.0')
gtk4_dep = dependency('gtk4')
webkitgtk_dep = dependency('webkitgtk-6.0')

valac_doctest = find_program('valac-0.58', 'valac')

core_install_libdir = get_option('prefix') / get_option('libdir')
drivers_install_dir = core_install_libdir / 'gslicer' / 'drivers'
gslicer_install_rpath = core_install_libdir + ':$ORIGIN/../' + get_option('libdir')

gslicer_resources = gnome.compile_resources(
    'gslicer-resources',
    'data/gslicer.gresource.xml',
    source_dir: ['web', 'data'],
)

core_deps = [
    glib_dep,
    gobject_dep,
    gio_dep,
    gee_dep,
    gmodule_dep,
    m_dep,
]

core_sources = files(
    'src/core/platform_helpers.c',
    'src/core/async_utils.vala',
    'src/core/geometry.gs',
    'src/core/stl.gs',
    'src/core/settings.gs',
    'src/core/slicer.gs',
    'src/core/gcode.gs',
    'src/core/driver.gs',
    'src/core/printers.gs',
    'src/core/viewport_protocol.gs',
)

gslicer_core_lib = shared_library(
    'gslicer-core',
    core_sources,
    dependencies: core_deps,
    vala_header: 'gslicer-core.h',
    vala_vapi: 'gslicer-core.vapi',
    c_args: [
        '-DGSLICER_SYSTEM_DRIVER_DIR="' + drivers_install_dir + '"',
    ],
    install: true,
)

subdir('drivers')

ui_sources = files(
    'src/ui/viewport.gs',
    'src/ui/printer_dialog.gs',
    'src/ui/window.gs',
)

gslicer_exe = executable(
    'gslicer',
    ui_sources + files('src/main.gs') + [gslicer_resources],
    link_with: gslicer_core_lib,
    dependencies: core_deps + [
        gtk4_dep,
        webkitgtk_dep,
    ],
    build_rpath: meson.project_build_root(),
    install_rpath: gslicer_install_rpath,
    install: true,
)

test(
    'doctests',
    valac_doctest,
    args: [
        '--doctest',
        '--doctest-format=tap',
        '--pkg=glib-2.0',
        '--pkg=gio-2.0',
        '--pkg=gee-0.8',
        '--pkg=gmodule-2.0',
        '-X', '-lm',
        '-X', '-DGSLICER_SYSTEM_DRIVER_DIR="' + drivers_install_dir + '"',
        meson.project_source_root() / 'src/core/platform_helpers.c',
        meson.project_source_root() / 'src/core/async_utils.vala',
        meson.project_source_root() / 'src/core/geometry.gs',
        meson.project_source_root() / 'src/core/stl.gs',
        meson.project_source_root() / 'src/core/settings.gs',
        meson.project_source_root() / 'src/core/slicer.gs',
        meson.project_source_root() / 'src/core/gcode.gs',
        meson.project_source_root() / 'src/core/driver.gs',
        meson.project_source_root() / 'src/core/printers.gs',
        meson.project_source_root() / 'src/core/viewport_protocol.gs',
    ],
    protocol: 'tap',
    timeout: 240,
)

test(
    'doctests-flashforge-driver',
    valac_doctest,
    args: [
        '--doctest',
        '--doctest-format=tap',
        '--pkg=glib-2.0',
        '--pkg=gio-2.0',
        '--pkg=gee-0.8',
        '--pkg=gmodule-2.0',
        '--vapidir=' + meson.project_build_root(),
        '--pkg=gslicer-core',
        '-X', '-I' + meson.project_build_root(),
        '-X', '-L' + meson.project_build_root(),
        '-X', '-lgslicer-core',
        '-X', '-Wl,-rpath,' + meson.project_build_root(),
        '-X', '-lm',
        meson.project_source_root() / 'drivers/flashforge/flashforge.gs',
        meson.project_source_root() / 'drivers/flashforge/driver.gs',
    ],
    depends: [gslicer_core_lib],
    protocol: 'tap',
    timeout: 180,
)

test_core_exe = executable(
    'test_core_pipeline',
    files('tests/test_core_pipeline.gs'),
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    build_rpath: meson.project_build_root(),
    install: false,
)

test(
    'integration-core-pipeline',
    test_core_exe,
    timeout: 60,
)

test_plugins_exe = executable(
    'test_driver_plugins',
    files('tests/test_driver_plugins.gs'),
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    build_rpath: meson.project_build_root(),
    install: false,
)

test(
    'integration-driver-plugins',
    test_plugins_exe,
    args: [flashforge_driver_mod.full_path()],
    depends: [flashforge_driver_mod],
    timeout: 60,
)

test_cli_exe = executable(
    'test_cli_integration',
    files('tests/test_cli_integration.gs'),
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    build_rpath: meson.project_build_root(),
    install: false,
)

test(
    'integration-cli',
    test_cli_exe,
    args: [gslicer_exe.full_path()],
    depends: [flashforge_driver_mod],
    timeout: 60,
)

test_ff_exe = executable(
    'test_flashforge_network',
    files('tests/test_flashforge_network.gs'),
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    build_rpath: meson.project_build_root(),
    install: false,
)

test(
    'integration-flashforge-network',
    test_ff_exe,
    args: [flashforge_driver_mod.full_path()],
    depends: [flashforge_driver_mod],
    timeout: 60,
)

test_pv_exe = executable(
    'test_printers_and_viewport',
    files('tests/test_printers_and_viewport.gs'),
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    build_rpath: meson.project_build_root(),
    install: false,
)

test(
    'integration-printers-and-viewport',
    test_pv_exe,
    args: [meson.project_source_root(), flashforge_driver_mod.full_path()],
    depends: [flashforge_driver_mod],
    timeout: 60,
)
