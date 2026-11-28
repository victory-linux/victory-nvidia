// VK_LAYER_VICTORY_spirv_fix: a Vulkan layer that repairs the SPIR-V dxil-spirv (vkd3d-proton)
// emits before it reaches NVIDIA's driver.
//
// Problem: for some of VIctory's shaders, the dxil-spirv of vkd3d-proton 3.1 emits a block without
// a terminator (e.g. "%8743 = OpLabel" right before "OpFunctionEnd") and merge blocks shared by
// several headers. NVIDIA's compiler (libnvidia-gpucomp 620.x) crashes on them (SIGILL / SIGSEGV
// in vkCreateComputePipelines). vkd3d-proton master emits valid SPIR-V; this stays as a safety net.
//
// Intercepted: vkCreateShaderModule, vkCreateComputePipelines, vkCreateGraphicsPipelines
// (including SPIR-V passed inline through a VkShaderModuleCreateInfo in a stage's pNext).
#include <pthread.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vk_layer.h>
#include <vulkan/vulkan.h>

#define LAYER_NAME "VK_LAYER_VICTORY_spirv_fix"
#define EXPORT __attribute__((visibility("default")))

// ---------------------------------------------------------------- SPIR-V repair
static int is_terminator(uint32_t op) {
    switch (op) {
    case 249: /* OpBranch */ case 250: /* OpBranchConditional */ case 251: /* OpSwitch */
    case 252: /* OpKill */ case 253: /* OpReturn */ case 254: /* OpReturnValue */
    case 255: /* OpUnreachable */ case 4416: /* OpTerminateInvocation */
    case 4448: /* OpIgnoreIntersectionKHR */ case 4449: /* OpTerminateRayKHR */
    case 5294: /* OpEmitMeshTasksEXT */ case 5380: /* OpIgnoreIntersectionNV */
    case 5381: /* OpTerminateRayNV */
        return 1;
    }
    return 0;
}

// Counts blocks without a terminator; -1 if the module is malformed (left alone).
static int count_missing(const uint32_t *w, size_t n) {
    if (n < 5 || w[0] != 0x07230203) return -1;
    int in_block = 0, missing = 0;
    for (size_t i = 5; i < n;) {
        uint32_t wc = w[i] >> 16, op = w[i] & 0xFFFF;
        if (wc == 0 || i + wc > n) return -1;
        if ((op == 248 /* OpLabel */ || op == 56 /* OpFunctionEnd */) && in_block) missing++, in_block = 0;
        if (op == 248) in_block = 1;
        else if (is_terminator(op)) in_block = 0;
        i += wc;
    }
    return missing;
}

static int log_enabled = -1;
static void logf_(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
static void logf_(const char *fmt, ...) {
    if (log_enabled < 0) log_enabled = getenv("VICTORY_SPIRV_FIX_QUIET") == NULL;
    if (!log_enabled) return;
    va_list ap; va_start(ap, fmt);
    fprintf(stderr, "[spirv-fix] "); vfprintf(stderr, fmt, ap); fputc('\n', stderr);
    va_end(ap);
}

// Pass 1: OpUnreachable for each block without a terminator. A copy (to free) or NULL.
static uint32_t *pass_terminators(const uint32_t *w, size_t n, size_t *out_n, int missing) {
    uint32_t *out = malloc((n + missing) * 4);
    if (!out) return NULL;
    memcpy(out, w, 5 * 4);
    size_t o = 5; int in_block = 0;
    for (size_t i = 5; i < n;) {
        uint32_t wc = w[i] >> 16, op = w[i] & 0xFFFF;
        if ((op == 248 || op == 56) && in_block) { out[o++] = (1u << 16) | 255; in_block = 0; }
        memcpy(out + o, w + i, wc * 4); o += wc;
        if (op == 248) in_block = 1;
        else if (is_terminator(op)) in_block = 0;
        i += wc;
    }
    *out_n = o;
    return out;
}

// Pass 2: one block declared as the merge (OpLoopMerge / OpSelectionMerge) of several headers of
// a function. dxil-spirv 3.1 does it (a) for nested loops left only by a return (the shared merge
// is a block holding only OpUnreachable) and (b) for "collector" switches nested in a switch that
// merge at the same block. NVIDIA's driver crashes on it (SIGSEGV). The second header (the inner
// one) gets a merge of its own, "OpLabel; OpUnreachable", added before OpFunctionEnd; its branches
// to the old merge become exits to the enclosing merge, and the old merge's OpPhi keep the same
// predecessors. A copy (to free) or NULL if there is nothing to do.
static uint32_t *pass_shared_merge(const uint32_t *w, size_t n, size_t *out_n, int *fixed) {
    uint32_t bound = w[3];
    uint32_t *seen = calloc(bound, 4);  // number of the function that already has this merge
    if (!seen) return NULL;
    // Count the duplicates
    int dups = 0; uint32_t fn = 1;
    for (size_t i = 5; i < n; i += w[i] >> 16) {
        uint32_t op = w[i] & 0xFFFF;
        if (op == 56) fn++;
        if ((op == 246 || op == 247) && w[i + 1] < bound) {
            uint32_t m = w[i + 1];
            if (seen[m] == fn) dups++;
            seen[m] = fn;
        }
    }
    uint32_t *out = NULL;
    if (dups > 0 && (out = malloc((n + dups * 3) * 4))) {
        memset(seen, 0, bound * 4);
        uint32_t *pending = malloc(dups * 4); int np = 0;
        uint32_t next = bound; size_t o = 5; fn = 1;
        memcpy(out, w, 5 * 4);
        for (size_t i = 5; i < n;) {
            uint32_t wc = w[i] >> 16, op = w[i] & 0xFFFF;
            if (op == 56) {
                for (int k = 0; k < np; k++) { out[o++] = (2u << 16) | 248; out[o++] = pending[k]; out[o++] = (1u << 16) | 255; }
                np = 0; fn++;
            }
            memcpy(out + o, w + i, wc * 4);
            if ((op == 246 || op == 247) && w[i + 1] < bound) {
                uint32_t m = w[i + 1];
                if (seen[m] == fn) { out[o + 1] = next; pending[np++] = next++; }
                seen[m] = fn;
            }
            o += wc; i += wc;
        }
        out[3] = next;
        *out_n = o;
        free(pending);
    }
    free(seen);
    *fixed = out ? dups : 0;
    return out;
}

// A repaired copy (to free), or NULL if there is nothing to do.
static uint32_t *fix_spirv(const uint32_t *w, size_t code_size, size_t *out_size) {
    size_t n = code_size / 4;
    int missing = count_missing(w, n);
    if (missing < 0) return NULL;
    uint32_t *a = NULL; size_t an = n;
    if (missing > 0 && !(a = pass_terminators(w, n, &an, missing))) return NULL;
    int merges = 0; size_t bn;
    uint32_t *b = pass_shared_merge(a ? a : w, an, &bn, &merges);
    if (!a && !b) return NULL;
    logf_("module of %zu bytes: %d block(s) without a terminator, %d shared merge(s) split",
          code_size, missing, merges);
    if (b) { free(a); *out_size = bn * 4; return b; }
    *out_size = an * 4;
    return a;
}

// ---------------------------------------------------------------- dispatch
typedef struct { void *key; PFN_vkGetInstanceProcAddr gipa; } inst_entry;
typedef struct {
    void *key; PFN_vkGetDeviceProcAddr gdpa;
    PFN_vkCreateShaderModule create_shader_module;
    PFN_vkCreateComputePipelines create_compute;
    PFN_vkCreateGraphicsPipelines create_graphics;
    PFN_vkDestroyDevice destroy_device;
} dev_entry;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static inst_entry insts[16];
static dev_entry devs[16];

static void *dkey(const void *h) { return *(void **)h; }  // the loader's dispatch key

static inst_entry *find_inst(const void *h) {
    void *k = dkey(h);
    for (int i = 0; i < 16; i++) if (insts[i].key == k) return &insts[i];
    return NULL;
}
static dev_entry *find_dev(const void *h) {
    void *k = dkey(h);
    for (int i = 0; i < 16; i++) if (devs[i].key == k) return &devs[i];
    return NULL;
}

// ---------------------------------------------------------------- interceptions
static VKAPI_ATTR VkResult VKAPI_CALL fix_CreateShaderModule(VkDevice device, const VkShaderModuleCreateInfo *ci,
                                                             const VkAllocationCallbacks *a, VkShaderModule *m) {
    dev_entry *d = find_dev(device);
    size_t sz; uint32_t *fixed = fix_spirv(ci->pCode, ci->codeSize, &sz);
    if (!fixed) return d->create_shader_module(device, ci, a, m);
    VkShaderModuleCreateInfo c = *ci; c.pCode = fixed; c.codeSize = sz;
    VkResult r = d->create_shader_module(device, &c, a, m);
    free(fixed);
    return r;
}

// Inline VkShaderModuleCreateInfo of a stage array, patched for the call and restored after it.
typedef struct { VkShaderModuleCreateInfo *ci; const uint32_t *code; size_t size; uint32_t *fixed; } patch;

static int patch_stages(const VkPipelineShaderStageCreateInfo *stages, uint32_t n, patch *p, int np, int max) {
    for (uint32_t s = 0; s < n; s++) {
        for (const VkBaseInStructure *it = stages[s].pNext; it; it = it->pNext) {
            if (it->sType != VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO || np >= max) continue;
            VkShaderModuleCreateInfo *ci = (VkShaderModuleCreateInfo *)it;
            size_t sz; uint32_t *fixed = fix_spirv(ci->pCode, ci->codeSize, &sz);
            if (!fixed) continue;
            p[np] = (patch){ ci, ci->pCode, ci->codeSize, fixed };
            ci->pCode = fixed; ci->codeSize = sz;
            np++;
        }
    }
    return np;
}
static void unpatch(patch *p, int np) {
    for (int i = 0; i < np; i++) { p[i].ci->pCode = p[i].code; p[i].ci->codeSize = p[i].size; free(p[i].fixed); }
}

#define MAX_PATCH 256
static VKAPI_ATTR VkResult VKAPI_CALL fix_CreateComputePipelines(VkDevice device, VkPipelineCache cache, uint32_t n,
        const VkComputePipelineCreateInfo *ci, const VkAllocationCallbacks *a, VkPipeline *out) {
    dev_entry *d = find_dev(device);
    patch p[MAX_PATCH]; int np = 0;
    for (uint32_t i = 0; i < n; i++) np = patch_stages(&ci[i].stage, 1, p, np, MAX_PATCH);
    VkResult r = d->create_compute(device, cache, n, ci, a, out);
    unpatch(p, np);
    return r;
}

static VKAPI_ATTR VkResult VKAPI_CALL fix_CreateGraphicsPipelines(VkDevice device, VkPipelineCache cache, uint32_t n,
        const VkGraphicsPipelineCreateInfo *ci, const VkAllocationCallbacks *a, VkPipeline *out) {
    dev_entry *d = find_dev(device);
    patch p[MAX_PATCH]; int np = 0;
    for (uint32_t i = 0; i < n; i++) np = patch_stages(ci[i].pStages, ci[i].stageCount, p, np, MAX_PATCH);
    VkResult r = d->create_graphics(device, cache, n, ci, a, out);
    unpatch(p, np);
    return r;
}

// ---------------------------------------------------------------- instance / device
static VKAPI_ATTR VkResult VKAPI_CALL fix_CreateInstance(const VkInstanceCreateInfo *ci, const VkAllocationCallbacks *a,
                                                         VkInstance *inst) {
    VkLayerInstanceCreateInfo *lci = (VkLayerInstanceCreateInfo *)ci->pNext;
    while (lci && !(lci->sType == VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO && lci->function == VK_LAYER_LINK_INFO))
        lci = (VkLayerInstanceCreateInfo *)lci->pNext;
    if (!lci) return VK_ERROR_INITIALIZATION_FAILED;
    PFN_vkGetInstanceProcAddr gipa = lci->u.pLayerInfo->pfnNextGetInstanceProcAddr;
    lci->u.pLayerInfo = lci->u.pLayerInfo->pNext;
    PFN_vkCreateInstance create = (PFN_vkCreateInstance)gipa(NULL, "vkCreateInstance");
    VkResult r = create(ci, a, inst);
    if (r != VK_SUCCESS) return r;
    pthread_mutex_lock(&lock);
    for (int i = 0; i < 16; i++) if (!insts[i].key) { insts[i] = (inst_entry){ dkey(*inst), gipa }; break; }
    pthread_mutex_unlock(&lock);
    logf_("layer active");
    return r;
}

static VKAPI_ATTR VkResult VKAPI_CALL fix_CreateDevice(VkPhysicalDevice pd, const VkDeviceCreateInfo *ci,
                                                       const VkAllocationCallbacks *a, VkDevice *dev) {
    VkLayerDeviceCreateInfo *lci = (VkLayerDeviceCreateInfo *)ci->pNext;
    while (lci && !(lci->sType == VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO && lci->function == VK_LAYER_LINK_INFO))
        lci = (VkLayerDeviceCreateInfo *)lci->pNext;
    if (!lci) return VK_ERROR_INITIALIZATION_FAILED;
    PFN_vkGetInstanceProcAddr gipa = lci->u.pLayerInfo->pfnNextGetInstanceProcAddr;
    PFN_vkGetDeviceProcAddr gdpa = lci->u.pLayerInfo->pfnNextGetDeviceProcAddr;
    lci->u.pLayerInfo = lci->u.pLayerInfo->pNext;
    PFN_vkCreateDevice create = (PFN_vkCreateDevice)gipa(NULL, "vkCreateDevice");
    VkResult r = create(pd, ci, a, dev);
    if (r != VK_SUCCESS) return r;
    dev_entry e = { dkey(*dev), gdpa,
        (PFN_vkCreateShaderModule)gdpa(*dev, "vkCreateShaderModule"),
        (PFN_vkCreateComputePipelines)gdpa(*dev, "vkCreateComputePipelines"),
        (PFN_vkCreateGraphicsPipelines)gdpa(*dev, "vkCreateGraphicsPipelines"),
        (PFN_vkDestroyDevice)gdpa(*dev, "vkDestroyDevice") };
    pthread_mutex_lock(&lock);
    for (int i = 0; i < 16; i++) if (!devs[i].key) { devs[i] = e; break; }
    pthread_mutex_unlock(&lock);
    return r;
}

static VKAPI_ATTR void VKAPI_CALL fix_DestroyDevice(VkDevice device, const VkAllocationCallbacks *a) {
    dev_entry *d = find_dev(device);
    PFN_vkDestroyDevice destroy = d->destroy_device;
    pthread_mutex_lock(&lock); d->key = NULL; pthread_mutex_unlock(&lock);
    destroy(device, a);
}

EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL fix_GetDeviceProcAddr(VkDevice device, const char *name) {
    if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)fix_GetDeviceProcAddr;
    if (!strcmp(name, "vkCreateShaderModule")) return (PFN_vkVoidFunction)fix_CreateShaderModule;
    if (!strcmp(name, "vkCreateComputePipelines")) return (PFN_vkVoidFunction)fix_CreateComputePipelines;
    if (!strcmp(name, "vkCreateGraphicsPipelines")) return (PFN_vkVoidFunction)fix_CreateGraphicsPipelines;
    if (!strcmp(name, "vkDestroyDevice")) return (PFN_vkVoidFunction)fix_DestroyDevice;
    return find_dev(device)->gdpa(device, name);
}

EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL fix_GetInstanceProcAddr(VkInstance instance, const char *name) {
    if (!strcmp(name, "vkGetInstanceProcAddr")) return (PFN_vkVoidFunction)fix_GetInstanceProcAddr;
    if (!strcmp(name, "vkCreateInstance")) return (PFN_vkVoidFunction)fix_CreateInstance;
    if (!strcmp(name, "vkCreateDevice")) return (PFN_vkVoidFunction)fix_CreateDevice;
    if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)fix_GetDeviceProcAddr;
    if (!strcmp(name, "vkCreateShaderModule")) return (PFN_vkVoidFunction)fix_CreateShaderModule;
    if (!strcmp(name, "vkCreateComputePipelines")) return (PFN_vkVoidFunction)fix_CreateComputePipelines;
    if (!strcmp(name, "vkCreateGraphicsPipelines")) return (PFN_vkVoidFunction)fix_CreateGraphicsPipelines;
    if (!strcmp(name, "vkDestroyDevice")) return (PFN_vkVoidFunction)fix_DestroyDevice;
    if (!instance) return NULL;
    return find_inst(instance)->gipa(instance, name);
}
