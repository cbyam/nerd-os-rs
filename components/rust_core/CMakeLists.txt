# Rust parts of the firmware (see README.md). cargo builds the crate as a
# static library, which is linked like any other component library.
# Requires the "esp" Rust toolchain (espup), see README.md.

# the headers layout_check.c checks the Rust mirrors of the IDF structs
# against, and those of the bindings (bindings.h); no public headers
idf_component_register(SRCS "posix_stubs.c" "layout_check.c" "ws_log.c" "wifi_sta.c"
    PRIV_REQUIRES tcp_transport driver esp_adc esp_wifi mbedtls lwip esp_http_client esp_app_format esp_http_server esp_netif esp_eth esp_partition app_update spiffs nvs_flash espressif__mdns lvgl esp_lcd esp_psram)

if(IDF_TARGET STREQUAL "esp32s3")
    set(RUST_TARGET "xtensa-esp32s3-espidf")
else()
    message(FATAL_ERROR "rust_core: no Rust target configured for IDF_TARGET ${IDF_TARGET}")
endif()

find_program(CARGO cargo HINTS "$ENV{CARGO_HOME}/bin" "$ENV{HOME}/.cargo/bin" REQUIRED)

set(CARGO_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/target")
set(RUST_LIB "${CARGO_TARGET_DIR}/${RUST_TARGET}/release/librust_core.a")

# A Rust panic normally traps right away; the ESP-IDF panic handler then prints
# PC and backtrace, which idf.py monitor resolves to the Rust source line.
# -DRUST_CORE_PANIC_MESSAGES=ON also prints Rust's panic message, but costs
# about 60 KB of flash for std's formatting and backtrace code.
# Since Rust 1.92 "immediate abort" is a panic strategy of its own; before,
# it was a build-std feature of core. Both toolchains build: esp 1.100.0.0
# (docker/Dockerfile, the local builds) and esp 1.80 (the CI image,
# shufps/esp-idf-builder-rs:5.3.6).
option(RUST_CORE_PANIC_MESSAGES "Keep Rust panic messages (~60 KB flash)" OFF)
execute_process(COMMAND ${CARGO} --version
    WORKING_DIRECTORY ${COMPONENT_DIR}
    OUTPUT_VARIABLE RUST_CARGO_VERSION
    OUTPUT_STRIP_TRAILING_WHITESPACE
    COMMAND_ERROR_IS_FATAL ANY)
if(NOT RUST_CARGO_VERSION MATCHES "^cargo ([0-9]+\\.[0-9]+)")
    message(FATAL_ERROR "rust_core: no version in '${RUST_CARGO_VERSION}'")
endif()
set(RUST_VERSION "${CMAKE_MATCH_1}")
message(STATUS "rust_core: ${RUST_CARGO_VERSION}")
set(RUST_PANIC_STRATEGY "abort")
set(RUST_PANIC "")
if(NOT RUST_CORE_PANIC_MESSAGES)
    if(RUST_VERSION VERSION_LESS "1.92")
        set(RUST_PANIC "-Zbuild-std-features=panic_immediate_abort")
    else()
        set(RUST_PANIC_STRATEGY "immediate-abort")
        set(RUST_PANIC "-Zpanic-immediate-abort")
    endif()
endif()

# GET /api/debug/screen (the display as BMP), for development only
option(RUST_CORE_SCREENSHOT "Display screenshot route (development only)" OFF)
if(RUST_CORE_SCREENSHOT)
    set(RUST_FEATURES "--features" "screenshot")
else()
    set(RUST_FEATURES "")
endif()

# the Kconfig values for the Rust constants (build.rs, src/sdkconfig.rs)
idf_build_get_property(RUST_CORE_SDKCONFIG SDKCONFIG)

# cargo tracks its own dependencies, so run it on every build and let it decide.
add_custom_target(rust_core_cargo
    COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${CARGO_TARGET_DIR} RUST_CORE_SDKCONFIG=${RUST_CORE_SDKCONFIG}
            CARGO_PROFILE_RELEASE_PANIC=${RUST_PANIC_STRATEGY}
            RUST_CORE_COMPILE_COMMANDS=${CMAKE_BINARY_DIR}/compile_commands.json
            ${CARGO} build --release --locked --target ${RUST_TARGET} ${RUST_FEATURES}
            -Zbuild-std=std,panic_abort ${RUST_PANIC}
    WORKING_DIRECTORY ${COMPONENT_DIR}
    BYPRODUCTS ${RUST_LIB}
    USES_TERMINAL
    COMMENT "Building rust_core with cargo")

# Rust std on ESP-IDF calls into newlib, pthread and vfs (opendir, ...), and
# rust_core into mbedtls (SHA-256), libsecp256k1, tcp_transport, log and
# esp_hw_support (esp_fill_random), and the mDNS component (mdns.rs); listing
# them makes them link after it.
add_prebuilt_library(rust_core_lib ${RUST_LIB}
    REQUIRES newlib pthread vfs mbedtls libsecp256k1 tcp_transport log esp_hw_support espressif__mdns esp_driver_gpio esp_http_server app_update spiffs esp_eth esp_driver_spi)
add_dependencies(${COMPONENT_LIB} rust_core_cargo)
target_link_libraries(${COMPONENT_LIB} INTERFACE rust_core_lib)
# the display (src/ui.rs) uses LVGL and the fonts and images of main; main references rust_core too, the static libraries are cyclic
# (the IDF names of the component libraries; main cannot be required)
target_link_libraries(rust_core_lib INTERFACE __idf_lvgl__lvgl __idf_main)

# See posix_stubs.c; -u makes the linker take our definition.
target_link_libraries(${COMPONENT_LIB} INTERFACE "-u chmod")
# the firmware entry point is in Rust (src/boot_firmware.rs)
target_link_libraries(${COMPONENT_LIB} INTERFACE "-u app_main")
# the websocket log hook (ws_log.c), referenced only by the Rust library
target_link_libraries(${COMPONENT_LIB} INTERFACE "-u ws_log_install" "-u ws_log_uninstall")
