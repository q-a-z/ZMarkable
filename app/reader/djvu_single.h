#pragma once
// Only the serialized reader worker can access this subset of DjVuLibre.
// No asynchronous DjVuDocument, URL loader or background threads are linked.
#define _GTHREADS_H_
#define HAVE_STDINCLUDES 1
#define HAVE_STDINT_H 1
#define HAVE_NAMESPACES 1
#define HAVE_LIMITS_H 1
#define HAVE_WCHAR_H 1
#define HAVE_STDLIB_H 1
#define HAVE_STRING_H 1
#define HAVE_UNISTD_H 1
#define HAVE_MEMMOVE 1
#define HAVE_STDARG_H 1
#define HAVE_CXX11 1
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#undef quad
namespace DJVU {
class GMonitor {};
class GMonitorLock { public: explicit GMonitorLock(GMonitor *) {} };
}
#include <errno.h>
namespace DJVU { using GCriticalSection = GMonitor; }
#include <unistd.h>
#define HAVE_INTEL_ATOMIC_BUILTINS 1
#define HAS_WCHAR 1
#include <wchar.h>
