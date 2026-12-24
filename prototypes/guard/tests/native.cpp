// Stands in for a mod's own DLL: leaves a mark as soon as Windows loads it.
#include <windows.h>
BOOL WINAPI DllMain(HINSTANCE h, DWORD why, LPVOID) {
	if (why == DLL_PROCESS_ATTACH) {
		char me[600]; GetModuleFileNameA(h, me, 600);
		lstrcpyA(me, strrchr(me, '\\') + 1); char to[700]; wsprintfA(to, "C:\\outside\\native_%s.txt", me);
		CloseHandle(CreateFileA(to, GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr));
	}
	return TRUE;
}
extern "C" __declspec(dllexport) unsigned char native_init(void *, void *, void *) { return 0; }
