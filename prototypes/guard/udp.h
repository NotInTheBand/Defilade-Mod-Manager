// UDP: what the game's own matches send, and everything else. Included by doors.h.
//
// A match through a Steam lobby goes through Steam's library, which has sockets of its own.
// What the engine itself sends then stays inside this PC, between the window and its battle.
// Only hosting or joining by address sends more. So the game's own ways can be let through one
// by one, and what is left is a mod or an address the player typed.
//
// Which ports and test servers the game uses is in a file named by DMM_DOORS_WAYS, a line each:
//   port <name> <first> [<last>]     names: host, announce, join, battle
//   test <server> <port>             a public server that tells the game how it is seen
// It isn't in this repository. Without it, nothing outside this PC counts as the game's own.
//
// A real match has to confirm that. So every way is counted in DMM_DOORS_NET, a text file for
// each copy of the game, without addresses, names or contents: logs get sent around.
#include <unordered_map>

struct Ports { string name; int first, last; };
static std::vector<Ports> g_ports;
static std::map<string, int> g_tests;          // server to port
static std::map<string, int> g_test_addresses; // where those are, under g_door_lock
static void read_ways(const wstring &file) {
	HANDLE h = file.empty() ? INVALID_HANDLE_VALUE : CreateFileW(file.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, 0, nullptr);
	if (h == INVALID_HANDLE_VALUE) return;
	char b[8192]; DWORD n = 0;
	ReadFile(h, b, sizeof b - 1, &n, nullptr); CloseHandle(h); b[n] = 0;
	for (char *line = b; line && *line;) {
		char *next = strchr(line, '\n'); if (next) *next++ = 0;
		char name[256]; int first, last;
		int got = sscanf(line, "port %31s %d %d", name, &first, &last);
		if (got >= 2) g_ports.push_back({ name, first, got == 3 ? last : first });
		else if (sscanf(line, "test %255s %d", name, &first) == 2) g_tests[name] = first;
		line = next;
	}
}

struct Tally { ULONGLONG out = 0, in = 0, bytes = 0, held = 0, peers = 0, first = 0, last = 0; };
static std::map<string, Tally> g_ways; // by a line that describes it
static const size_t MOST_WAYS = 400, MOST_PEERS = 20000;
static bool g_ways_new = false;
static wstring g_net_file;
static ULONGLONG g_begun = 0;
static std::mutex g_net_lock; // never taken together with g_door_lock

struct PeerKey {
	SOCKET s; unsigned char at[16]; int port;
	bool operator==(const PeerKey &o) const { return s == o.s && port == o.port && !memcmp(at, o.at, 16); }
};
struct PeerHash {
	size_t operator()(const PeerKey &k) const {
		uint64_t a, b; memcpy(&a, k.at, 8); memcpy(&b, k.at + 8, 8);
		return (size_t)((a * 31 + b) * 0x9E3779B97F4A7C15ull ^ ((uint64_t)k.s << 17) ^ (uint64_t)k.port);
	}
};
struct Peer { bool theirs = false, passed = false; ULONGLONG until = 0; int most = 0; Tally *way = nullptr; };
static std::unordered_map<PeerKey, Peer, PeerHash> g_peers;

static bool peer_key(SOCKET s, const sockaddr *a, PeerKey *k) {
	memset(k, 0, sizeof *k); k->s = s;
	if (a->sa_family == AF_INET) {
		auto x = (const sockaddr_in *)a;
		k->at[10] = k->at[11] = 0xff; memcpy(&k->at[12], &x->sin_addr, 4); k->port = ntohs(x->sin_port);
	} else if (a->sa_family == AF_INET6) {
		auto x = (const sockaddr_in6 *)a;
		memcpy(k->at, &x->sin6_addr, 16); k->port = ntohs(x->sin6_port);
	} else return false;
	return true;
}
static int local_port(SOCKET s) {
	sockaddr_storage a; int l = sizeof a;
	return getsockname(s, (sockaddr *)&a, &l) ? 0 : ntohs(((sockaddr_in *)&a)->sin_port); // in the same place for IPv6
}
// Any other port could tell which router or friend it was, so it isn't written down.
static string port_name(int p) {
	for (auto &x : g_ports) if (p >= x.first && p <= x.last) return x.name;
	for (int k : { 53, 80, 443, 1900, 3478, 5351, 19302 }) if (p == k) return std::to_string(k);
	return "other";
}
static bool is_test(const char *b, int n) { // asks a server how it sees us (STUN)
	static const unsigned char cookie[4] = { 0x21, 0x12, 0xA4, 0x42 };
	return b && n >= 20 && (unsigned char)b[0] < 4 && !memcmp(b + 4, cookie, 4);
}

// Which program on this PC has a UDP port: the game or a copy of it, another one, none, or
// one that Windows doesn't name.
enum class Owner { game, other, none, unknown };
static Owner udp_owner(int port) {
	std::vector<char> buf(65536);
	Owner found = Owner::none;
	for (ULONG family : { (ULONG)AF_INET, (ULONG)AF_INET6 }) {
		DWORD size = (DWORD)buf.size(), e;
		while ((e = GetExtendedUdpTable(buf.data(), &size, FALSE, family, UDP_TABLE_OWNER_PID, 0)) == ERROR_INSUFFICIENT_BUFFER) buf.resize(size += 4096);
		if (e) { if (found == Owner::none) found = Owner::unknown; continue; }
		auto check = [&](DWORD p, DWORD pid) {
			if (ntohs((u_short)p) != port || found == Owner::other) return;
			if (!pid) { if (found == Owner::none) found = Owner::unknown; return; }
			HANDLE q = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
			wchar_t b[32768]; DWORD n = 32768;
			bool own = pid == GetCurrentProcessId() || (q && QueryFullProcessImageNameW(q, 0, b, &n) && real_path(b) == g_exe);
			if (q) CloseHandle(q);
			found = own ? Owner::game : Owner::other;
		};
		if (family == AF_INET) { auto t = (MIB_UDPTABLE_OWNER_PID *)buf.data(); for (DWORD i = 0; i < t->dwNumEntries; i++) check(t->table[i].dwLocalPort, t->table[i].dwOwningPid); }
		else { auto t = (MIB_UDP6TABLE_OWNER_PID *)buf.data(); for (DWORD i = 0; i < t->dwNumEntries; i++) check(t->table[i].dwLocalPort, t->table[i].dwOwningPid); }
	}
	return found;
}

static Tally *way(const string &name) {
	auto it = g_ways.find(name);
	if (it == g_ways.end()) {
		it = g_ways.emplace(g_ways.size() < MOST_WAYS ? name : "more", Tally()).first;
		if (!it->second.first) it->second.first = GetTickCount64();
	}
	return &it->second;
}
static void count(Tally *w, bool out, int bytes, bool held) {
	(held ? w->held : out ? w->out : w->in)++;
	if (!held) w->bytes += bytes > 0 ? bytes : 0;
	w->last = GetTickCount64();
	g_ways_new = true;
}
static void count_tcp(const string &where, int port, bool held) {
	std::lock_guard<std::mutex> l(g_net_lock);
	count(way("tcp " + where + " to:" + port_name(port)), true, 0, held);
}
static void write_ways() {
	string out;
	{
		std::lock_guard<std::mutex> l(g_net_lock);
		static ULONGLONG last = 0; // the first line changes all the time, so that is written less often
		if (!g_ways_new && GetTickCount64() - last < 20000) return;
		g_ways_new = false; last = GetTickCount64();
		int n; LPWSTR *av = CommandLineToArgvW(GetCommandLineW(), &n);
		LocalFree(av);
		LARGE_INTEGER second; QueryPerformanceFrequency(&second);
		char b[200];
		snprintf(b, sizeof b, "copy of the game with %d settings, open for %llu s, looked at %llu paths in %llu ms\r\n", n - 1,
			(GetTickCount64() - g_begun) / 1000, (ULONGLONG)g_paths, (ULONGLONG)(g_path_ticks * 1000 / second.QuadPart));
		out = b;
		for (auto &x : g_ways) {
			auto &w = x.second;
			snprintf(b, sizeof b, " | sent %llu, got %llu, held %llu, %llu bytes, %llu places, %llu s to %llu s\r\n", w.out, w.in, w.held, w.bytes, w.peers, (w.first - g_begun) / 1000, (w.last - g_begun) / 1000);
			out += x.first + b;
		}
	}
	HANDLE h = CreateFileW((g_net_file + L"-" + std::to_wstring(GetCurrentProcessId()) + L".txt").c_str(), GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_ALWAYS, 0, nullptr);
	if (h == INVALID_HANDLE_VALUE) return;
	DWORD w; WriteFile(h, out.data(), (DWORD)out.size(), &w, nullptr); CloseHandle(h);
}
