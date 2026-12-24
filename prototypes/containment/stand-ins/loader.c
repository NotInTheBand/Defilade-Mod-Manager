// Stands in for DefiladeSE: writes a log and passes the call on to libsentry_orig.dll.
#include <windows.h>
#include <stdio.h>
typedef unsigned char (*Entry)(void *, void *, void *);
__declspec(dllexport) unsigned char sentry_gdextension_init(void *a, void *b, void *c) {
	HMODULE lib = LoadLibraryA("libsentry_orig.dll");
	FILE *f = fopen("mods\\DefiladeSE\\defiladese_native.log", "a");
	if (f) { fprintf(f, "stand-in loader, original %s\n", lib ? "found" : "missing"); fclose(f); }
	return lib ? ((Entry)GetProcAddress(lib, "sentry_gdextension_init"))(a, b, c) : 0;
}
