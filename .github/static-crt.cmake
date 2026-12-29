# Opus, the sound codec, chooses its C runtime itself. The released exe has the static one (`+crt-static`), and on ARM64
# it does not link with both. build.yml gives this file to CMake as a toolchain file, the only way in from outside.
set(OPUS_STATIC_RUNTIME ON CACHE BOOL "")
