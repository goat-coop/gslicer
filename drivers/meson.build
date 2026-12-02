flashforge_driver_sources = files(
    'flashforge/flashforge.gs',
    'flashforge/driver.gs',
)

flashforge_driver_mod = shared_module(
    'gslicer_driver_flashforge',
    flashforge_driver_sources,
    link_with: gslicer_core_lib,
    dependencies: core_deps,
    include_directories: include_directories('..'),
    install_rpath: gslicer_install_rpath,
    install: true,
    install_dir: drivers_install_dir,
)
