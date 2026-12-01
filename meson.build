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
gtk4_dep = dependency('gtk4')
webkitgtk_dep = dependency('webkitgtk-6.0')

valac_doctest = find_program('valac-0.58', 'valac')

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
    m_dep,
]

core_sources = files(
    'src/core/async_utils.vala',
    'src/core/geometry.gs',
    'src/core/stl.gs',
    'src/core/settings.gs',
    'src/core/slicer.gs',
    'src/core/gcode.gs',
    'src/core/flashforge.gs',
    'src/core/printers.gs',
    'src/core/viewport_protocol.gs',
)

ui_sources = files(
    'src/ui/viewport.gs',
    'src/ui/printer_dialog.gs',
    'src/ui/window.gs',
)

gslicer_exe = executable(
    'gslicer',
    core_sources + ui_sources + files('src/main.gs') + [gslicer_resources],
    dependencies: core_deps + [
        gtk4_dep,
        webkitgtk_dep,
    ],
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
        '-X', '-lm',
        meson.project_source_root() / 'src/core/async_utils.vala',
        meson.project_source_root() / 'src/core/geometry.gs',
        meson.project_source_root() / 'src/core/stl.gs',
        meson.project_source_root() / 'src/core/settings.gs',
        meson.project_source_root() / 'src/core/slicer.gs',
        meson.project_source_root() / 'src/core/gcode.gs',
        meson.project_source_root() / 'src/core/flashforge.gs',
        meson.project_source_root() / 'src/core/printers.gs',
        meson.project_source_root() / 'src/core/viewport_protocol.gs',
    ],
    protocol: 'tap',
    timeout: 240,
)

test_core_exe = executable(
    'test_core_pipeline',
    core_sources + files('tests/test_core_pipeline.gs'),
    dependencies: core_deps,
    install: false,
)

test(
    'integration-core-pipeline',
    test_core_exe,
    timeout: 60,
)

test_cli_exe = executable(
    'test_cli_integration',
    core_sources + files('tests/test_cli_integration.gs'),
    dependencies: core_deps,
    install: false,
)

test(
    'integration-cli',
    test_cli_exe,
    args: [gslicer_exe.full_path()],
    timeout: 60,
)

test_ff_exe = executable(
    'test_flashforge_network',
    core_sources + files('tests/test_flashforge_network.gs'),
    dependencies: core_deps,
    install: false,
)

test(
    'integration-flashforge-network',
    test_ff_exe,
    timeout: 60,
)

test_pv_exe = executable(
    'test_printers_and_viewport',
    core_sources + files('tests/test_printers_and_viewport.gs'),
    dependencies: core_deps,
    install: false,
)

test(
    'integration-printers-and-viewport',
    test_pv_exe,
    args: [meson.project_source_root()],
    timeout: 60,
)
