// Stands in for the program outside the game that opens the mods folder when asked.
#include <windows.h>
int main() {
	HANDLE e = CreateEventW(nullptr, FALSE, FALSE, L"dmm-ask-test");
	CloseHandle(CreateFileA("C:\\game\\helper-ready", GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr));
	if (WaitForSingleObject(e, 60000) == WAIT_OBJECT_0)
		CloseHandle(CreateFileA("C:\\game\\asked", GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr));
}
