// SPDX-License-Identifier: GPL-2.0-only
/* The probe in an app process, which has the seccomp filter zygote installs. */
#include <android/native_activity.h>

void abfs_probe_run(const char *dir);

__attribute__((visibility("default")))
void ANativeActivity_onCreate(ANativeActivity *activity, void *saved, size_t saved_size)
{
	(void) saved;
	(void) saved_size;
	abfs_probe_run(activity->internalDataPath);
	ANativeActivity_finish(activity);
}
