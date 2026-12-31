#include "binding.h"
// Separate translation unit: references must remain loads, even at -Os.
const struct zm_binding zm_map = { .magic = "ZM_STORAGE_V1!!" };
const struct zm_owner_record zm_owner = { .magic = "ZM_PROFILE_V1!!" };
