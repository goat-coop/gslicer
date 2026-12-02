idf_component_register(
    INCLUDE_DIRS "include"
    REQUIRES lwip freertos
)

set(GSLICER_PROXY_LIB "${CMAKE_CURRENT_LIST_DIR}/target/riscv32imac-unknown-none-elf/release/libgslicer_proxy.a")

if(EXISTS "${GSLICER_PROXY_LIB}")
    add_prebuilt_library(gslicer_proxy_rust "${GSLICER_PROXY_LIB}" REQUIRES lwip freertos)
    target_link_libraries(${COMPONENT_LIB} INTERFACE gslicer_proxy_rust)
else()
    message(WARNING "Missing ${GSLICER_PROXY_LIB}. Build it with: cargo rustc --lib --target riscv32imac-unknown-none-elf --release --features freertos-runtime --crate-type staticlib --offline")
endif()
