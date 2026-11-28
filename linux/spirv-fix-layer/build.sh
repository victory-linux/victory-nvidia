#!/bin/sh
# Builds the layer and writes its manifest beside it (with this folder's absolute path).
# Vulkan headers: the system's (vulkan-headers package), else Khronos' are fetched into vk-include/.
set -e
cd "$(dirname "$0")"
INC=""
if [ ! -f /usr/include/vulkan/vk_layer.h ]; then
    if [ ! -d vk-include ]; then
        curl -sL https://github.com/KhronosGroup/Vulkan-Headers/archive/refs/tags/v1.4.363.tar.gz \
            | tar xz --strip-components=1 Vulkan-Headers-1.4.363/include
        mv include vk-include
    fi
    INC="-I vk-include"
fi
gcc -O2 -shared -fPIC -fvisibility=hidden -Wall $INC -o libVkLayer_VICTORY_spirv_fix.so spirv_fix_layer.c -lpthread
cat > VkLayer_VICTORY_spirv_fix.json <<EOF
{
    "file_format_version": "1.0.0",
    "layer": {
        "name": "VK_LAYER_VICTORY_spirv_fix",
        "type": "GLOBAL",
        "library_path": "$(pwd)/libVkLayer_VICTORY_spirv_fix.so",
        "api_version": "1.4.363",
        "implementation_version": "1",
        "description": "Repairs dxil-spirv SPIR-V (blocks without a terminator, shared merge blocks) before NVIDIA's compiler",
        "functions": {
            "vkGetInstanceProcAddr": "fix_GetInstanceProcAddr",
            "vkGetDeviceProcAddr": "fix_GetDeviceProcAddr"
        }
    }
}
EOF
echo "built: $(pwd)/libVkLayer_VICTORY_spirv_fix.so"
