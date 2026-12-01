project(
    'gslicer',
    ['c', 'vala'],
    version: '0.1.0',
    meson_version: '>= 0.60.0',
)

cc = meson.get_compiler('c')
m_dep = cc.find_library('m', required: false)

glib_dep = dependency('glib-2.0')
gobject_dep = dependency('gobject-2.0')
gio_dep = dependency('gio-2.0')
gee_dep = dependency('gee-0.8')
gtk4_dep = dependency('gtk4')
epoxy_dep = dependency('epoxy')

valac_doctest = find_program('valac-0.58', 'valac')

vapi_dir = meson.project_source_root() / 'vapi'

core_sources = files(
    'src/core/geometry.gs',
    'src/core/stl.gs',
    'src/core/settings.gs',
    'src/core/slicer.gs',
    'src/core/gcode.gs',
)

ui_sources = files(
    'src/ui/viewport.gs',
)

executable(
    'gslicer',
    core_sources + ui_sources + files('src/main.gs'),
    dependencies: [
        glib_dep,
        gobject_dep,
        gio_dep,
        gee_dep,
        gtk4_dep,
        epoxy_dep,
        m_dep,
    ],
    vala_args: [
        '--vapidir=' + vapi_dir,
        '--pkg=epoxy',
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
        meson.project_source_root() / 'src/core/geometry.gs',
        meson.project_source_root() / 'src/core/stl.gs',
        meson.project_source_root() / 'src/core/settings.gs',
        meson.project_source_root() / 'src/core/slicer.gs',
        meson.project_source_root() / 'src/core/gcode.gs',
    ],
    protocol: 'tap',
    timeout: 120,
)
