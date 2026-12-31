/* Exercise the profile rules on the host. This does not emulate CAAM or eMMC. */
#include <assert.h>
#include <string.h>
#define K_MUTEX_DEFINE(name)     int name
#define K_SEM_DEFINE(name, a, b) int name __attribute__((unused))
#define k_mutex_lock(m, timeout) ((void)(m))
#define k_mutex_unlock(m)        ((void)(m))
#define atomic_t                 int
#define atomic_inc(p)            (++*(p))
#define atomic_get(p)            (*(p))
#define BUILD_ASSERT(e)          _Static_assert(e, #e)
#define PLAIN                    1024
#include "../app/src/preferences.inc"
