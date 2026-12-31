#pragma once
#include <stdint.h>
struct zm_file {
    uint32_t block, offset;
    unsigned char marker[40], extents[60];
};
struct zm_binding {
    char magic[16];
    unsigned char uuid[16];
    uint32_t settings_data;
    struct zm_file settings, primary, secondary, ink, content;
    char first[41], last[41];
};
_Static_assert(sizeof(struct zm_binding)==660, "binding v1 ABI");
extern const struct zm_binding zm_map;

// Populated by the Mac only for the target device. No private material.
struct zm_owner_record {
    char magic[16], host[96], binding[16];
    uint32_t ca_len, allow_pair;
    char pem[1024];
    unsigned char ca[4096];
};
_Static_assert(sizeof(struct zm_owner_record)==5256, "owner v1 ABI");
extern const struct zm_owner_record zm_owner;
