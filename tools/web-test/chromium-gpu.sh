#!/bin/sh
exec /usr/bin/chromium "$@" --enable-unsafe-webgpu --enable-features=Vulkan,UseSkiaRenderer --use-angle=swiftshader --use-webgpu-adapter=swiftshader --ignore-gpu-blocklist --disable-vulkan-surface
