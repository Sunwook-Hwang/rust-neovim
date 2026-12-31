# rvim: modified (Apache-2.0 4(b)): PatchLibuv.cmake changes one file of libuv after the download
get_externalproject_options(libuv ${DEPS_IGNORE_SHA})
ExternalProject_Add(libuv
  DOWNLOAD_DIR ${DEPS_DOWNLOAD_DIR}/libuv
  PATCH_COMMAND ${CMAKE_COMMAND} -P ${CMAKE_CURRENT_LIST_DIR}/PatchLibuv.cmake
  CMAKE_ARGS ${DEPS_CMAKE_ARGS}
    -D CMAKE_INSTALL_LIBDIR=lib
    -D BUILD_TESTING=OFF
    -D LIBUV_BUILD_SHARED=OFF
    -D UV_LINT_W4=OFF
  ${EXTERNALPROJECT_OPTIONS})
