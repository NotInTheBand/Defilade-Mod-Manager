#include <windows.h>
#include <cstdio>
#include <initializer_list>
int main(int n, char **v) {
	for (int i = 1; i < n; i++) for (DWORD a : { 0x12019Bu, 0xC0000000u, 0x120089u, 0x100003u }) {
		HANDLE h = CreateFileA(v[i], a, 0, nullptr, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
		printf("%s %08lx: %lu\n", v[i], a, h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
	}
}
