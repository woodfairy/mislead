cmake_minimum_required(VERSION 3.20)
project(MISLEAD VERSION 0.1.0 LANGUAGES NONE)

find_program(CARGO_EXECUTABLE cargo REQUIRED)
if(NOT LLVM_CONFIG)
  if(DEFINED ENV{LLVM_SYS_231_PREFIX})
    find_program(LLVM_CONFIG NAMES llvm-config llvm-config-23
      HINTS "$ENV{LLVM_SYS_231_PREFIX}/bin" NO_DEFAULT_PATH)
  endif()
  if(NOT LLVM_CONFIG)
    find_program(LLVM_CONFIG NAMES llvm-config-23 llvm-config REQUIRED)
  endif()
endif()
execute_process(COMMAND "${LLVM_CONFIG}" --version OUTPUT_VARIABLE LLVM_VERSION
  OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
if(NOT LLVM_VERSION MATCHES "^23\\.")
  message(FATAL_ERROR "LLVM 23 is required; ${LLVM_CONFIG} reports ${LLVM_VERSION}")
endif()
execute_process(COMMAND "${LLVM_CONFIG}" --prefix OUTPUT_VARIABLE LLVM_PREFIX
  OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)

if(CMAKE_BUILD_TYPE STREQUAL "Release")
  set(CARGO_PROFILE release)
  set(CARGO_PROFILE_ARG --release)
else()
  set(CARGO_PROFILE debug)
  set(CARGO_PROFILE_ARG)
endif()
set(CARGO_OUTPUT "${CMAKE_BINARY_DIR}/cargo-target")
set(CARGO_ENV "LLVM_SYS_231_PREFIX=${LLVM_PREFIX}" "LLVM_CONFIG=${LLVM_CONFIG}"
  "CARGO_TARGET_DIR=${CARGO_OUTPUT}")
add_custom_target(mislead ALL
  COMMAND "${CMAKE_COMMAND}" -E env ${CARGO_ENV} "${CARGO_EXECUTABLE}" build --locked --workspace ${CARGO_PROFILE_ARG}
  WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
  USES_TERMINAL)

include(CTest)
if(BUILD_TESTING)
  add_test(NAME integration COMMAND "${CMAKE_COMMAND}" -E env ${CARGO_ENV}
    sh "${CMAKE_SOURCE_DIR}/scripts/test-rust.sh")
  set_tests_properties(integration PROPERTIES WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}")
endif()
install(PROGRAMS "${CARGO_OUTPUT}/${CARGO_PROFILE}/mislead"
  "${CARGO_OUTPUT}/${CARGO_PROFILE}/mislead-benchmark"
  "${CARGO_OUTPUT}/${CARGO_PROFILE}/mislead-evaluate" DESTINATION bin)
if(APPLE)
  set(PLUGIN_SUFFIX dylib)
else()
  set(PLUGIN_SUFFIX so)
endif()
install(FILES "${CARGO_OUTPUT}/${CARGO_PROFILE}/libmislead_llvm_plugin.${PLUGIN_SUFFIX}"
  DESTINATION lib)
