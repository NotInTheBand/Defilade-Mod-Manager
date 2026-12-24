// Stands in for the game's own Sentry library.
typedef struct { int level; void *data; void (*init)(void *, int); void (*deinit)(void *, int); } Init;
static void nothing(void *d, int l) {}
__declspec(dllexport) unsigned char sentry_gdextension_init(void *a, void *b, Init *i) {
	i->level = 0; i->init = nothing; i->deinit = nothing;
	return 1;
}
