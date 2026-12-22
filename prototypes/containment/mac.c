// The Mac version of the fence: the library the loader replaces closes the door behind itself.
// Steam starts the game as always, and nothing has to be started twice.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int sandbox_init(const char *profile, uint64_t flags, char **error);

typedef struct {
	int32_t minimum_level;
	void *userdata;
	void (*initialize)(void *, int32_t);
	void (*deinitialize)(void *, int32_t);
} Init;

static void nothing(void *data, int32_t level) {}

__attribute__((visibility("default"))) uint8_t sentry_gdextension_init(void *get, void *lib, Init *init) {
	const char *home = getenv("REAL_HOME"), *game = getenv("GAME"), *save = getenv("SAVE");
	// A second copy is already inside, and asking twice is an error.
	if (!getenv("DMM_FENCED") && getenv("FENCE") && *getenv("FENCE") && home && game && save) {
		char profile[8192];
		// The last rule that matches wins.
		snprintf(profile, sizeof profile,
				"(version 1)(allow default)"
				"(deny file-write* (subpath \"/Applications\") (subpath \"/Volumes\"))"
				"(deny file-read* file-write* (subpath \"%s\"))"
				"(allow file-read-metadata (subpath \"%s\"))"
				"(allow file-read* file-write* (subpath \"%s\") (subpath \"%s\"))"
				"(deny process-exec*)(allow process-exec* (subpath \"%s\"))"
				"(deny appleevent-send)(deny lsopen)",
				home, home, game, save, game);
		char *error = NULL;
		if (sandbox_init(profile, 0, &error)) {
			fprintf(stderr, "fence failed: %s\n", error);
			exit(99);
		}
		setenv("DMM_FENCED", "1", 1);
	}
	init->minimum_level = 0;
	init->userdata = NULL;
	init->initialize = nothing;
	init->deinitialize = nothing;
	return 1;
}
