/*
 * Native MicroPython C module (_goat_c) compiled into micropython.wasm.
 * Bridges MicroPython scripts (`import goat`) to gslicer.wasm and the browser host.
 */

#include <emscripten.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "py/obj.h"
#include "py/objstr.h"
#include "py/runtime.h"

#define GOAT_ABI_VERSION 1

EM_JS(int, goat_js_load_triangles_tools, (const char *name_ptr, int name_len, const void *data_ptr, int float_len, const void *tools_ptr, int tools_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.loadTrianglesF32 !== "function") return -1;
    const name = UTF8ToString(name_ptr, name_len);
    const view = new Float32Array(HEAPU8.buffer, data_ptr, float_len).slice();
    const tools = (tools_ptr && tools_len > 0) ? new Uint8Array(HEAPU8.buffer, tools_ptr, tools_len).slice() : null;
    return host.loadTrianglesF32(name, view, tools) | 0;
});

EM_JS(int, goat_js_layer_count, (void), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.layerCount !== "function") return 0;
    return host.layerCount() | 0;
});

EM_JS(char *, goat_js_export_layer_json, (int layer_idx), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.exportLayerJson !== "function") return 0;
    const s = host.exportLayerJson(layer_idx);
    if (s === null || s === undefined) return 0;
    const str = String(s);
    const bytes = lengthBytesUTF8(str) + 1;
    const ptr = _malloc(bytes);
    if (!ptr) return 0;
    stringToUTF8(str, ptr, bytes);
    return ptr;
});

EM_JS(int, goat_js_import_layer_json, (int layer_idx, const char *json_ptr, int json_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.importLayerJson !== "function") return -1;
    const json = UTF8ToString(json_ptr, json_len);
    return host.importLayerJson(layer_idx, json) | 0;
});

EM_JS(int, goat_js_repackage, (void), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.repackage !== "function") return -1;
    return host.repackage() | 0;
});

EM_JS(int, goat_js_apply_settings_json, (const char *json_ptr, int json_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.applySettingsJson !== "function") return -1;
    const json = UTF8ToString(json_ptr, json_len);
    return host.applySettingsJson(json) | 0;
});

EM_JS(double, goat_js_drool_level, (void), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.droolLevel !== "function") return 0.85;
    return Number(host.droolLevel());
});

EM_JS(int, goat_js_ui_register, (const char *schema_ptr, int schema_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.uiRegister !== "function") return 0;
    const schema = UTF8ToString(schema_ptr, schema_len);
    return host.uiRegister(schema) | 0;
});

EM_JS(char *, goat_js_ui_get_values_json, (void), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.uiGetValuesJson !== "function") return 0;
    const s = host.uiGetValuesJson();
    if (s === null || s === undefined) return 0;
    const str = String(s);
    const bytes = lengthBytesUTF8(str) + 1;
    const ptr = _malloc(bytes);
    if (!ptr) return 0;
    stringToUTF8(str, ptr, bytes);
    return ptr;
});

EM_JS(char *, goat_js_store_get, (const char *key_ptr, int key_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.storeGet !== "function") return 0;
    const key = UTF8ToString(key_ptr, key_len);
    const s = host.storeGet(key);
    if (s === null || s === undefined) return 0;
    const str = String(s);
    const bytes = lengthBytesUTF8(str) + 1;
    const ptr = _malloc(bytes);
    if (!ptr) return 0;
    stringToUTF8(str, ptr, bytes);
    return ptr;
});

EM_JS(int, goat_js_store_set, (const char *key_ptr, int key_len, const char *val_ptr, int val_len), {
    const host = globalThis.__gslicerGoatHost;
    if (!host || typeof host.storeSet !== "function") return 0;
    const key = UTF8ToString(key_ptr, key_len);
    const val = UTF8ToString(val_ptr, val_len);
    return host.storeSet(key, val) | 0;
});

EM_JS(void, goat_js_toast, (const char *msg_ptr, int msg_len, int is_err), {
    const host = globalThis.__gslicerGoatHost;
    const msg = UTF8ToString(msg_ptr, msg_len);
    if (host && typeof host.toast === "function") {
        host.toast(msg, is_err !== 0);
    } else if (is_err) {
        console.error("[goat]", msg);
    } else {
        console.log("[goat]", msg);
    }
});

EM_JS(int, goat_js_pending_file_len, (void), {
    const host = globalThis.__gslicerGoatHost;
    return host && host._pendingFile ? (host._pendingFile.byteLength | 0) : 0;
});

EM_JS(void, goat_js_copy_pending_file, (void *dst_ptr), {
    const host = globalThis.__gslicerGoatHost;
    if (host && host._pendingFile) {
        HEAPU8.set(host._pendingFile, dst_ptr);
        host._pendingFile = null;
    }
});

static mp_obj_t take_c_str_or_none(char *ptr) {
    if (ptr == NULL) {
        return mp_const_none;
    }
    mp_obj_t out = mp_obj_new_str(ptr, strlen(ptr));
    free(ptr);
    return out;
}

static mp_obj_t goat_abi_version(void) {
    return mp_obj_new_int(GOAT_ABI_VERSION);
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_abi_version_obj, goat_abi_version);

static mp_obj_t goat_load_triangles_f32(mp_obj_t name_obj, mp_obj_t buf_obj) {
    size_t name_len = 0;
    const char *name_ptr = mp_obj_str_get_data(name_obj, &name_len);
    mp_buffer_info_t bufinfo;
    mp_get_buffer_raise(buf_obj, &bufinfo, MP_BUFFER_READ);
    if (bufinfo.len == 0 || (bufinfo.len % 4) != 0) {
        mp_raise_ValueError(MP_ERROR_TEXT("triangle buffer length must be a non-empty multiple of 4 bytes"));
    }
    int float_len = (int)(bufinfo.len / 4);
    int rc = goat_js_load_triangles_tools(name_ptr, (int)name_len, bufinfo.buf, float_len, NULL, 0);
    return mp_obj_new_int(rc);
}
static MP_DEFINE_CONST_FUN_OBJ_2(goat_load_triangles_f32_obj, goat_load_triangles_f32);

static mp_obj_t goat_load_triangles_tools_f32(mp_obj_t name_obj, mp_obj_t buf_obj, mp_obj_t tools_obj) {
    size_t name_len = 0;
    const char *name_ptr = mp_obj_str_get_data(name_obj, &name_len);
    mp_buffer_info_t bufinfo;
    mp_get_buffer_raise(buf_obj, &bufinfo, MP_BUFFER_READ);
    if (bufinfo.len == 0 || (bufinfo.len % 4) != 0) {
        mp_raise_ValueError(MP_ERROR_TEXT("triangle buffer length must be a non-empty multiple of 4 bytes"));
    }
    mp_buffer_info_t toolsinfo;
    mp_get_buffer_raise(tools_obj, &toolsinfo, MP_BUFFER_READ);
    int float_len = (int)(bufinfo.len / 4);
    int rc = goat_js_load_triangles_tools(name_ptr, (int)name_len, bufinfo.buf, float_len, toolsinfo.buf, (int)toolsinfo.len);
    return mp_obj_new_int(rc);
}
static MP_DEFINE_CONST_FUN_OBJ_3(goat_load_triangles_tools_f32_obj, goat_load_triangles_tools_f32);

static mp_obj_t goat_layer_count(void) {
    return mp_obj_new_int(goat_js_layer_count());
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_layer_count_obj, goat_layer_count);

static mp_obj_t goat_export_layer_json(mp_obj_t idx_obj) {
    int idx = mp_obj_get_int(idx_obj);
    return take_c_str_or_none(goat_js_export_layer_json(idx));
}
static MP_DEFINE_CONST_FUN_OBJ_1(goat_export_layer_json_obj, goat_export_layer_json);

static mp_obj_t goat_import_layer_json(mp_obj_t idx_obj, mp_obj_t json_obj) {
    int idx = mp_obj_get_int(idx_obj);
    size_t json_len = 0;
    const char *json_ptr = mp_obj_str_get_data(json_obj, &json_len);
    return mp_obj_new_int(goat_js_import_layer_json(idx, json_ptr, (int)json_len));
}
static MP_DEFINE_CONST_FUN_OBJ_2(goat_import_layer_json_obj, goat_import_layer_json);

static mp_obj_t goat_repackage(void) {
    return mp_obj_new_int(goat_js_repackage());
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_repackage_obj, goat_repackage);

static mp_obj_t goat_apply_settings_json(mp_obj_t json_obj) {
    size_t json_len = 0;
    const char *json_ptr = mp_obj_str_get_data(json_obj, &json_len);
    return mp_obj_new_int(goat_js_apply_settings_json(json_ptr, (int)json_len));
}
static MP_DEFINE_CONST_FUN_OBJ_1(goat_apply_settings_json_obj, goat_apply_settings_json);

static mp_obj_t goat_drool_level(void) {
    return mp_obj_new_float((mp_float_t)goat_js_drool_level());
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_drool_level_obj, goat_drool_level);

static mp_obj_t goat_ui_register(mp_obj_t schema_obj) {
    size_t schema_len = 0;
    const char *schema_ptr = mp_obj_str_get_data(schema_obj, &schema_len);
    return mp_obj_new_int(goat_js_ui_register(schema_ptr, (int)schema_len));
}
static MP_DEFINE_CONST_FUN_OBJ_1(goat_ui_register_obj, goat_ui_register);

static mp_obj_t goat_ui_get_values_json(void) {
    return take_c_str_or_none(goat_js_ui_get_values_json());
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_ui_get_values_json_obj, goat_ui_get_values_json);

static mp_obj_t goat_store_get(mp_obj_t key_obj) {
    size_t key_len = 0;
    const char *key_ptr = mp_obj_str_get_data(key_obj, &key_len);
    return take_c_str_or_none(goat_js_store_get(key_ptr, (int)key_len));
}
static MP_DEFINE_CONST_FUN_OBJ_1(goat_store_get_obj, goat_store_get);

static mp_obj_t goat_store_set(mp_obj_t key_obj, mp_obj_t val_obj) {
    size_t key_len = 0;
    size_t val_len = 0;
    const char *key_ptr = mp_obj_str_get_data(key_obj, &key_len);
    const char *val_ptr = mp_obj_str_get_data(val_obj, &val_len);
    return mp_obj_new_int(goat_js_store_set(key_ptr, (int)key_len, val_ptr, (int)val_len));
}
static MP_DEFINE_CONST_FUN_OBJ_2(goat_store_set_obj, goat_store_set);

static mp_obj_t goat_toast(size_t n_args, const mp_obj_t *args) {
    size_t msg_len = 0;
    const char *msg_ptr = mp_obj_str_get_data(args[0], &msg_len);
    int is_err = (n_args > 1 && mp_obj_is_true(args[1])) ? 1 : 0;
    goat_js_toast(msg_ptr, (int)msg_len, is_err);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(goat_toast_obj, 1, 2, goat_toast);

static mp_obj_t goat_take_pending_file_bytes(void) {
    int n = goat_js_pending_file_len();
    if (n <= 0) {
        return mp_obj_new_bytes(NULL, 0);
    }
    vstr_t vstr;
    vstr_init_len(&vstr, (size_t)n);
    goat_js_copy_pending_file(vstr.buf);
    return mp_obj_new_bytes_from_vstr(&vstr);
}
static MP_DEFINE_CONST_FUN_OBJ_0(goat_take_pending_file_bytes_obj, goat_take_pending_file_bytes);

static const mp_rom_map_elem_t goat_c_module_globals_table[] = {
    { MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR__goat_c) },
    { MP_ROM_QSTR(MP_QSTR_abi_version), MP_ROM_PTR(&goat_abi_version_obj) },
    { MP_ROM_QSTR(MP_QSTR_load_triangles_f32), MP_ROM_PTR(&goat_load_triangles_f32_obj) },
    { MP_ROM_QSTR(MP_QSTR_load_triangles_tools_f32), MP_ROM_PTR(&goat_load_triangles_tools_f32_obj) },
    { MP_ROM_QSTR(MP_QSTR_layer_count), MP_ROM_PTR(&goat_layer_count_obj) },
    { MP_ROM_QSTR(MP_QSTR_export_layer_json), MP_ROM_PTR(&goat_export_layer_json_obj) },
    { MP_ROM_QSTR(MP_QSTR_import_layer_json), MP_ROM_PTR(&goat_import_layer_json_obj) },
    { MP_ROM_QSTR(MP_QSTR_repackage), MP_ROM_PTR(&goat_repackage_obj) },
    { MP_ROM_QSTR(MP_QSTR_apply_settings_json), MP_ROM_PTR(&goat_apply_settings_json_obj) },
    { MP_ROM_QSTR(MP_QSTR_drool_level), MP_ROM_PTR(&goat_drool_level_obj) },
    { MP_ROM_QSTR(MP_QSTR_ui_register), MP_ROM_PTR(&goat_ui_register_obj) },
    { MP_ROM_QSTR(MP_QSTR_ui_get_values_json), MP_ROM_PTR(&goat_ui_get_values_json_obj) },
    { MP_ROM_QSTR(MP_QSTR_store_get), MP_ROM_PTR(&goat_store_get_obj) },
    { MP_ROM_QSTR(MP_QSTR_store_set), MP_ROM_PTR(&goat_store_set_obj) },
    { MP_ROM_QSTR(MP_QSTR_toast), MP_ROM_PTR(&goat_toast_obj) },
    { MP_ROM_QSTR(MP_QSTR_take_pending_file_bytes), MP_ROM_PTR(&goat_take_pending_file_bytes_obj) },
};
static MP_DEFINE_CONST_DICT(goat_c_module_globals, goat_c_module_globals_table);

const mp_obj_module_t mp_module_goat_c = {
    .base = { &mp_type_module },
    .globals = (mp_obj_dict_t *)&goat_c_module_globals,
};

MP_REGISTER_MODULE(MP_QSTR__goat_c, mp_module_goat_c);
