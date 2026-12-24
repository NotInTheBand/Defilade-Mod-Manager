// What a mod can reach without touching a file: the internet, the home network, links, the
// clipboard, the screen, the microphone, and program code of its own. Included by guard.cpp.
//
// DMM_DOORS=tell (default) lets everything through and tells the program outside the game
// once about each. ask holds it until the person has answered out there. off does nothing.
// A question never comes back as an error while it waits: a connection just looks slow.
// DMM_DOORS_PIPE is the pipe to that program. DMM_DOORS_UDP=1 also holds UDP that isn't one of
// the game's own ways (udp.h). It is off until a real match has confirmed those.
#include <mmdeviceapi.h>
#include <atomic>
#include <condition_variable>
#include <map>
#include <mutex>
#include <set>
#include <thread>
#include <tlhelp32.h>
#include <iphlpapi.h>
using std::string;

enum class Doors { off, tell, ask };
enum class Answer { wait, yes, no };
static Doors g_doors = Doors::tell;
static bool g_udp = false;
static wstring g_pipe;
static std::mutex g_door_lock;
static std::condition_variable g_answered;
static std::map<string, Answer> g_answers; // by "kind\twhat"
static std::vector<string> g_unsent;
static const size_t MOST_QUESTIONS = 300;

static string utf8(const wstring &s) {
	string o(s.size() * 3 + 1, 0);
	int n = WideCharToMultiByte(CP_UTF8, 0, s.data(), (int)s.size(), &o[0], (int)o.size(), nullptr, nullptr);
	o.resize(n > 0 ? n : 0);
	return o;
}
// One line on the pipe, so nothing in it may look like another.
static string clean(string s) {
	if (s.size() > 1500) s.resize(1500);
	for (auto &c : s) if ((unsigned char)c < 32 || c == 127) c = '?';
	return s;
}
static void note_door(const string &kind, const string &what) {
	wstring w(what.size() + 1, 0);
	w.resize(MultiByteToWideChar(CP_UTF8, 0, what.data(), (int)what.size(), &w[0], (int)w.size()));
	refuse(("(door) " + kind).c_str(), w);
}
static bool is_address(const char *s) { in6_addr x; return inet_pton(AF_INET, s, &x) == 1 || inet_pton(AF_INET6, s, &x) == 1; }
// The log gets sent around, and an address or a link can say who a player is. The program
// outside the game hears the whole of it and shows it to the player alone.
static string for_log(const string &kind, const string &what) {
	if (kind == "link") {
		size_t at = what.find("://"), end = at == string::npos ? at : what.find_first_of("/?#", at + 3);
		return at == string::npos ? "a link" : what.substr(0, end);
	}
	if (kind == "this-pc" || kind == "code" || kind == "clipboard" || kind == "screen" || kind == "microphone" || kind == "router") return what;
	if (is_address(what.c_str())) return what.find(':') == string::npos ? "an IPv4 address" : "an IPv6 address";
	if (!what.compare(0, 4, "stun")) return what; // a public test server, never a player
	size_t dot = what.rfind('.');
	return "a name" + (dot == string::npos ? string() : " ending in " + what.substr(dot));
}
static void tell_outside(const string &line) {
	if (g_unsent.size() < MOST_QUESTIONS) g_unsent.push_back(line + "\n");
}

// Only `ask` mode ever answers anything but yes.
static Answer ask(const string &kind, const string &raw) {
	if (g_doors == Doors::off) return Answer::yes;
	string what = clean(raw), key = kind + "\t" + what;
	bool first = false;
	Answer a = g_doors == Doors::ask ? Answer::wait : Answer::yes;
	{
		std::lock_guard<std::mutex> l(g_door_lock);
		auto it = g_answers.find(key);
		if (it != g_answers.end()) return it->second;
		if (g_answers.size() >= MOST_QUESTIONS) return a;
		g_answers[key] = a;
		tell_outside((g_doors == Doors::ask ? "ASK\t" : "SAW\t") + key);
		first = true;
	}
	if (first) note_door(kind, for_log(kind, what));
	return a;
}
// For calls that can't be put off. The program outside answers at once from what the person
// chose earlier, and asks for the next time otherwise.
static Answer ask_now(const string &kind, const string &what) {
	Answer a = ask(kind, what);
	if (a != Answer::wait) return a;
	std::unique_lock<std::mutex> l(g_door_lock);
	auto &now = g_answers[kind + "\t" + clean(what)];
	g_answered.wait_for(l, std::chrono::seconds(2), [&] { return now != Answer::wait; });
	return now;
}

static void heard(const string &line) {
	size_t tab = line.find('\t');
	if (tab == string::npos) return;
	string word = line.substr(0, tab), key = line.substr(tab + 1);
	std::lock_guard<std::mutex> l(g_door_lock);
	auto it = g_answers.find(key);
	if (it == g_answers.end() || g_doors != Doors::ask) return;
	if (word == "YES") it->second = Answer::yes;
	if (word == "NO") it->second = Answer::no;
	g_answered.notify_all();
}

static void talk() {
	string in;
	HANDLE pipe = INVALID_HANDLE_VALUE;
	size_t told = 0; // of g_unsent, on this connection
	for (;; Sleep(20)) {
		if (pipe == INVALID_HANDLE_VALUE) {
			// Exactly what the pipe gives to the fenced game (WHO_MAY in doors.rs). GENERIC_WRITE would
			// also ask to put up a pipe of that name, and then the fence refuses all of it.
			pipe = CreateFileW(g_pipe.c_str(), 0x12019B, 0, nullptr, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
			if (pipe == INVALID_HANDLE_VALUE) { Sleep(300); continue; }
			told = 0; // the program outside may be a new one, so it hears all of it again
			in.clear();
		}
		string out;
		{
			std::lock_guard<std::mutex> l(g_door_lock);
			for (; told < g_unsent.size(); told++) out += g_unsent[told];
		}
		DWORD n = 0;
		bool ok = out.empty() || (WriteFile(pipe, out.data(), (DWORD)out.size(), &n, nullptr) && n == out.size());
		while (ok) {
			char buf[4096];
			DWORD there = 0;
			ok = PeekNamedPipe(pipe, nullptr, 0, nullptr, &there, nullptr);
			if (!ok || !there) break;
			ok = ReadFile(pipe, buf, sizeof buf, &n, nullptr);
			in.append(buf, n);
			if (in.size() > 65536) ok = false;
			for (size_t end; (end = in.find('\n')) != string::npos; in.erase(0, end + 1)) heard(in.substr(0, end));
		}
		if (!ok) { CloseHandle(pipe); pipe = INVALID_HANDLE_VALUE; }
	}
}

#include "udp.h"
// --- the network ----------------------------------------------------------
// In ask mode a name is not looked up before the person said yes, because the lookup itself
// can carry data out. The mod gets a stand-in address from ranges that lead nowhere, and
// connecting to it tells us which name was meant.
struct Place { string name; int state = 0; in_addr v4{}; in6_addr v6{}; bool has4 = false, has6 = false; };
static std::vector<Place> g_places;            // stand-in n is place n - 1
static std::map<string, string> g_names;       // tell mode: address to name
static const uint32_t STAND_IN = 0xC6120000;   // 198.18.0.0/15, kept free for tests
static const unsigned char STAND_IN6[14] = { 0xfd, 0x53, 0x44, 0x4d, 0x4d };

// By socket: the stand-ins it sent to, for telling answers from other packets of the same
// computer, and the port it listens on.
static std::map<SOCKET, std::set<int>> g_sent_to;
static std::map<SOCKET, int> g_listening;

static decltype(&getaddrinfo) was_getaddrinfo = getaddrinfo;

struct Target { bool v6 = false, loop = false, lan = false; int place = -1; uint32_t v4 = 0; bool is4 = false; int port = 0; string text; };
static bool is_lan(uint32_t v) {
	return (v >> 24) == 10 || (v >> 16) == 0xC0A8 || (v >> 20) == 0xAC1 || (v >> 16) == 0xA9FE || (v >> 28) >= 0xE || v == 0xFFFFFFFF || (v >> 22) == (0x64400000 >> 22);
}
static Target look(const sockaddr *a) {
	Target t;
	char b[64] = "";
	if (a->sa_family == AF_INET) {
		auto s = (const sockaddr_in *)a;
		t.is4 = true; t.v4 = ntohl(s->sin_addr.s_addr); t.port = ntohs(s->sin_port);
	} else if (a->sa_family == AF_INET6) {
		auto s = (const sockaddr_in6 *)a;
		auto &x = s->sin6_addr;
		t.v6 = true; t.port = ntohs(s->sin6_port);
		if (IN6_IS_ADDR_V4MAPPED(&x)) { t.is4 = true; memcpy(&t.v4, &x.s6_addr[12], 4); t.v4 = ntohl(t.v4); }
		else {
			inet_ntop(AF_INET6, (void *)&x, b, sizeof b);
			t.text = b;
			t.loop = IN6_IS_ADDR_LOOPBACK(&x) || IN6_IS_ADDR_UNSPECIFIED(&x);
			t.lan = IN6_IS_ADDR_LINKLOCAL(&x) || IN6_IS_ADDR_SITELOCAL(&x) || (x.s6_addr[0] & 0xfe) == 0xfc || x.s6_addr[0] == 0xff;
			if (!memcmp(x.s6_addr, STAND_IN6, 14)) { t.place = x.s6_addr[14] * 256 + x.s6_addr[15] - 1; t.lan = false; }
		}
	}
	if (t.is4) {
		in_addr v; v.s_addr = htonl(t.v4);
		inet_ntop(AF_INET, &v, b, sizeof b);
		t.text = b;
		t.loop = (t.v4 >> 24) == 127 || t.v4 == 0;
		t.lan = is_lan(t.v4);
		if ((t.v4 & 0xFFFE0000) == STAND_IN) t.place = (int)(t.v4 & 0x1FFFF) - 1;
	}
	std::lock_guard<std::mutex> l(g_door_lock);
	if (t.place >= (int)g_places.size() || g_doors != Doors::ask) t.place = -1;
	if (t.place >= 0) t.text = g_places[t.place].name;
	else if (auto it = g_names.find(t.text); it != g_names.end()) t.text = it->second;
	return t;
}

static INT WSAAPI h_getaddrinfo(PCSTR node, PCSTR service, const ADDRINFOA *hints, PADDRINFOA *res) {
	if (g_doors == Doors::off || !node || !*node || is_address(node) || !_stricmp(node, "localhost")) return was_getaddrinfo(node, service, hints, res);
	string name = clean(node);
	for (auto &c : name) c = (char)tolower((unsigned char)c);
	while (!name.empty() && name.back() == '.') name.pop_back();
	bool test = g_tests.count(name);
	if (g_doors == Doors::tell || test) {
		int e = was_getaddrinfo(node, service, hints, res);
		if (e == 0) {
			std::lock_guard<std::mutex> l(g_door_lock);
			for (auto p = *res; p && g_names.size() < 2000; p = p->ai_next) {
				char b[64] = "";
				if (p->ai_family == AF_INET) inet_ntop(AF_INET, &((sockaddr_in *)p->ai_addr)->sin_addr, b, sizeof b);
				if (p->ai_family == AF_INET6) inet_ntop(AF_INET6, &((sockaddr_in6 *)p->ai_addr)->sin6_addr, b, sizeof b);
				g_names[b] = name;
				if (test) g_test_addresses[b] = g_tests[name];
			}
		}
		// A lookup can carry data by itself, so it is told even if nothing connects.
		if (!test) ask("web", name);
		return e;
	}
	int n;
	{
		std::lock_guard<std::mutex> l(g_door_lock);
		for (n = 0; n < (int)g_places.size() && g_places[n].name != name;) n++;
		if (n == (int)g_places.size()) {
			if (n >= 4000) return WSAHOST_NOT_FOUND;
			g_places.emplace_back();
			g_places[n].name = name;
		}
	}
	n++;
	char fake[64];
	ADDRINFOA h{};
	if (hints) { h = *hints; h.ai_canonname = nullptr; h.ai_addr = nullptr; h.ai_next = nullptr; }
	if (h.ai_family == AF_INET6) snprintf(fake, sizeof fake, "fd53:444d:4d00::%x", n);
	else { h.ai_family = AF_INET; snprintf(fake, sizeof fake, "198.18.%d.%d", n >> 8, n & 255); }
	h.ai_flags = AI_NUMERICHOST;
	return was_getaddrinfo(fake, service, &h, res); // so the engine can free it as usual
}

// 1: found, 0: still looking, -1: there is no such place.
static int find_place(int n) {
	std::lock_guard<std::mutex> l(g_door_lock);
	Place &p = g_places[n];
	if (p.state == 0) {
		p.state = 1;
		string name = p.name;
		std::thread([n, name] {
			ADDRINFOA h{}, *r = nullptr;
			h.ai_family = AF_UNSPEC; h.ai_flags = AI_ADDRCONFIG;
			int e = was_getaddrinfo(name.c_str(), nullptr, &h, &r);
			std::lock_guard<std::mutex> l(g_door_lock);
			Place &p = g_places[n];
			for (auto i = e ? nullptr : r; i; i = i->ai_next) {
				if (i->ai_family == AF_INET && !p.has4) { p.v4 = ((sockaddr_in *)i->ai_addr)->sin_addr; p.has4 = true; }
				if (i->ai_family == AF_INET6 && !p.has6) { p.v6 = ((sockaddr_in6 *)i->ai_addr)->sin6_addr; p.has6 = true; }
			}
			if (!e) freeaddrinfo(r);
			p.state = p.has4 || p.has6 ? 2 : 3;
		}).detach();
	}
	if (p.state == 3) { p.state = 0; return -1; } // the next try looks again
	return p.state == 2;
}
// Writes the real address of a place the way this socket needs it. 0 if it can't.
static int real_address(const Target &t, sockaddr_storage *out) {
	std::lock_guard<std::mutex> l(g_door_lock);
	Place &p = g_places[t.place];
	memset(out, 0, sizeof *out);
	if (!t.v6) {
		auto s = (sockaddr_in *)out;
		s->sin_family = AF_INET; s->sin_port = htons((u_short)t.port); s->sin_addr = p.v4;
		return p.has4 ? sizeof *s : 0;
	}
	auto s = (sockaddr_in6 *)out;
	s->sin6_family = AF_INET6; s->sin6_port = htons((u_short)t.port);
	if (p.has4) { s->sin6_addr.s6_addr[10] = s->sin6_addr.s6_addr[11] = 0xff; memcpy(&s->sin6_addr.s6_addr[12], &p.v4, 4); }
	else s->sin6_addr = p.v6;
	return sizeof *s;
}
// Whether the program listening on a port of this PC is the game itself.
static bool own_port(int port) {
	{
		std::lock_guard<std::mutex> l(g_door_lock);
		for (auto &x : g_listening) if (x.second == port) return true;
	}
	// Or another copy of it. Wine doesn't tell which program it is, and then the person is asked.
	std::vector<char> buf(65536);
	bool own = false;
	for (ULONG family : { (ULONG)AF_INET, (ULONG)AF_INET6 }) {
		DWORD size = (DWORD)buf.size(), e;
		while ((e = GetExtendedTcpTable(buf.data(), &size, FALSE, family, TCP_TABLE_OWNER_PID_LISTENER, 0)) == ERROR_INSUFFICIENT_BUFFER) buf.resize(size + 4096);
		if (e) continue;
		auto check = [&](DWORD p, DWORD pid) {
			if (ntohs((u_short)p) != port) return;
			HANDLE q = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
			wchar_t b[32768]; DWORD n = 32768;
			own = pid == GetCurrentProcessId() || (q && QueryFullProcessImageNameW(q, 0, b, &n) && real_path(b) == g_exe);
			if (q) CloseHandle(q);
		};
		if (family == AF_INET) { auto t = (MIB_TCPTABLE_OWNER_PID *)buf.data(); for (DWORD i = 0; i < t->dwNumEntries; i++) check(t->table[i].dwLocalPort, t->table[i].dwOwningPid); }
		else { auto t = (MIB_TCP6TABLE_OWNER_PID *)buf.data(); for (DWORD i = 0; i < t->dwNumEntries; i++) check(t->table[i].dwLocalPort, t->table[i].dwOwningPid); }
	}
	return own;
}

static string where(const Target &t) {
	if (t.place >= 0) return "name";
	return t.loop ? "this-pc" : t.lan ? "home" : t.is4 ? "far IPv4" : "far IPv6";
}
// One of the game's own ways to send UDP outside this PC, or "".
static string own_way(const Target &t, int from, bool theirs, int len) {
	// Somebody who joined by address spoke first.
	if (port_name(from) == "host" && theirs) return "answer";
	// Hosting by address says so on the home network.
	if (t.is4 && port_name(t.port) == "announce" && t.lan && (t.v4 & 0xFF) == 0xFF) return "announce";
	// How the game finds out its own address. Only its servers would get what a mod sends there.
	if (t.is4 && len <= 200) {
		char b[64]; in_addr v; v.s_addr = htonl(t.v4);
		inet_ntop(AF_INET, &v, b, sizeof b);
		std::lock_guard<std::mutex> l(g_door_lock);
		auto it = g_test_addresses.find(b);
		if (it != g_test_addresses.end() && it->second == t.port) return "test";
	}
	return "";
}
static bool is_router(const Target &t) { return t.port == 1900 && ((t.is4 && t.v4 == 0xEFFFFFFA) || (t.v6 && !t.is4 && !t.text.compare(0, 2, "ff"))); }
// `known` is false if the answer may be another one soon.
static Answer may_send(const Target &t, int from, bool theirs, int len, string *kind, bool *known) {
	*known = true;
	if (t.place >= 0) { *kind = "asks"; return ask("web", t.text); }
	if (t.loop) {
		Owner o = udp_owner(t.port);
		*known = o == Owner::game;
		if (o != Owner::other) { *kind = o == Owner::game ? "the game" : o == Owner::none ? "nobody there" : "owner unknown"; return Answer::yes; }
	} else {
		*kind = own_way(t, from, theirs, len);
		if (!kind->empty()) return Answer::yes;
	}
	*kind = "asks";
	Answer a = t.loop ? ask("this-pc", "UDP port " + std::to_string(t.port)) : is_router(t) ? ask("router", "find")
		: port_name(from) == "host" || port_name(from) == "join" ? ask("match", t.text) // typed by the player, or by a mod
		: ask(t.lan ? "udp-home" : "udp", t.text);
	return g_udp ? a : Answer::yes;
}
static Answer may_connect(const Target &t) {
	Answer a = Answer::yes;
	if (t.place >= 0) a = ask("web", t.text);
	else if (!t.loop) a = ask(t.lan ? "home" : "web", t.text);
	else if (!own_port(t.port)) a = ask("this-pc", "port " + std::to_string(t.port));
	count_tcp(where(t), t.port, a != Answer::yes);
	return a;
}
// Decides about a call that goes to `a`. Points `a` and `n` at the real address if it was a
// stand-in. 0 to go on, or the error to give.
static int door(SOCKET s, const sockaddr *&a, int &n, sockaddr_storage *real, const char *data = nullptr, int len = 0) {
	if (g_doors == Doors::off || !a || n < (int)sizeof(sockaddr_in) || (a->sa_family != AF_INET && a->sa_family != AF_INET6)) return 0;
	int type = 0, l = sizeof type;
	getsockopt(s, SOL_SOCKET, SO_TYPE, (char *)&type, &l);
	Target t = look(a);
	Answer said;
	if (type == SOCK_DGRAM) {
		PeerKey k; bool theirs = false, known; string kind;
		peer_key(s, a, &k);
		{ std::lock_guard<std::mutex> g(g_net_lock); auto it = g_peers.find(k); theirs = it != g_peers.end() && it->second.theirs; }
		int from = local_port(s);
		said = may_send(t, from, theirs, len, &kind, &known);
		std::lock_guard<std::mutex> g(g_net_lock);
		Tally *w = way("udp " + where(t) + " to:" + port_name(t.port) + " from:" + port_name(from) + (theirs ? " they first" : " we first") + (is_test(data, len) ? " test" : "") + " (" + kind + ")");
		count(w, true, len, said != Answer::yes);
		if (g_peers.size() >= MOST_PEERS) g_peers.clear();
		Peer &p = g_peers[k];
		if (!p.way) w->peers++;
		p.theirs = theirs; p.way = w;
		// Asked again now and then, because another program can take the port over.
		p.passed = said == Answer::yes && t.place < 0;
		p.most = kind == "test" ? 200 : 65536;
		p.until = GetTickCount64() + (known ? 5000 : 500);
	} else said = may_connect(t);
	if (said == Answer::wait) return WSAEWOULDBLOCK;
	if (said == Answer::no) return WSAEACCES;
	if (t.place < 0) return 0;
	int found = find_place(t.place);
	if (found == 0) return WSAEWOULDBLOCK;
	int size = found > 0 ? real_address(t, real) : 0;
	if (!size) return WSAEHOSTUNREACH;
	// A name the person agreed to may lead into their own home. That is another question.
	Target to = look((sockaddr *)real);
	if (to.loop || to.lan) {
		said = to.loop && own_port(to.port) ? Answer::yes : ask(to.loop ? "this-pc" : "home", to.loop ? "port " + std::to_string(to.port) : to.text);
		if (said != Answer::yes) return said == Answer::wait ? WSAEWOULDBLOCK : WSAEACCES;
	}
	if (type == SOCK_DGRAM) {
		std::lock_guard<std::mutex> l(g_door_lock);
		g_sent_to[s].insert(t.place);
	}
	a = (sockaddr *)real; n = size;
	return 0;
}
static int WINAPI h_connect(SOCKET s, const sockaddr *a, int n) {
	sockaddr_storage r;
	if (int e = door(s, a, n, &r)) { WSASetLastError(e); return SOCKET_ERROR; }
	return connect(s, a, n);
}
static int WINAPI h_WSAConnect(SOCKET s, const sockaddr *a, int n, LPWSABUF x, LPWSABUF y, LPQOS q, LPQOS q2) {
	sockaddr_storage r;
	if (int e = door(s, a, n, &r)) { WSASetLastError(e); return SOCKET_ERROR; }
	return WSAConnect(s, a, n, x, y, q, q2);
}
static int WINAPI h_sendto(SOCKET s, const char *b, int len, int flags, const sockaddr *a, int n) {
	// A battle sends thousands of these, so a place that was looked at goes straight through.
	PeerKey k;
	if (g_doors != Doors::off && a && n >= (int)sizeof(sockaddr_in) && peer_key(s, a, &k)) {
		std::unique_lock<std::mutex> l(g_net_lock);
		auto it = g_peers.find(k);
		if (it != g_peers.end() && it->second.passed && len <= it->second.most && GetTickCount64() < it->second.until) {
			count(it->second.way, true, len, false);
			l.unlock();
			return sendto(s, b, len, flags, a, n);
		}
	}
	sockaddr_storage r;
	int e = door(s, a, n, &r, b, len);
	if (e == WSAEWOULDBLOCK) return len; // lost on the way, as UDP may be
	if (e) { WSASetLastError(e); return SOCKET_ERROR; }
	return sendto(s, b, len, flags, a, n);
}
// Answers have to come from the stand-in, or the mod doesn't know who is talking.
static int WINAPI h_recvfrom(SOCKET s, char *b, int len, int flags, sockaddr *a, int *n) {
	int got = recvfrom(s, b, len, flags, a, n);
	if (got < 0 || !a || g_doors == Doors::off) return got;
	PeerKey k;
	if (peer_key(s, a, &k)) {
		std::unique_lock<std::mutex> l(g_net_lock);
		auto it = g_peers.find(k);
		if (it != g_peers.end()) count(it->second.way, false, got, false);
		else {
			l.unlock();
			Target t = look(a);
			string name = "udp " + where(t) + " to:" + port_name(t.port) + " from:" + port_name(local_port(s)) + " they first";
			l.lock();
			if (g_peers.size() >= MOST_PEERS) g_peers.clear();
			Peer &p = g_peers[k];
			p.theirs = true; p.way = way(name); p.way->peers++;
			count(p.way, false, got, false);
		}
	}
	if (g_doors != Doors::ask) return got;
	std::lock_guard<std::mutex> l(g_door_lock);
	auto sent = g_sent_to.find(s);
	if (sent == g_sent_to.end()) return got;
	for (int i : sent->second) {
		Place &p = g_places[i];
		uint32_t fake = htonl(STAND_IN + (uint32_t)i + 1);
		if (a->sa_family == AF_INET && p.has4) {
			auto &x = ((sockaddr_in *)a)->sin_addr;
			if (x.s_addr == p.v4.s_addr) { x.s_addr = fake; break; }
		} else if (a->sa_family == AF_INET6) {
			auto &x = ((sockaddr_in6 *)a)->sin6_addr;
			if (p.has4 && IN6_IS_ADDR_V4MAPPED(&x) && !memcmp(&x.s6_addr[12], &p.v4, 4)) { memcpy(&x.s6_addr[12], &fake, 4); break; }
		}
	}
	return got;
}
static int WINAPI h_listen(SOCKET s, int n) {
	int r = listen(s, n);
	sockaddr_storage a; int l = sizeof a;
	if (!r && !getsockname(s, (sockaddr *)&a, &l)) {
		std::lock_guard<std::mutex> g(g_door_lock);
		g_listening[s] = ntohs(((sockaddr_in *)&a)->sin_port); // in the same place for IPv6
	}
	return r;
}
static int WINAPI h_closesocket(SOCKET s) {
	{
		std::lock_guard<std::mutex> l(g_door_lock);
		g_sent_to.erase(s); g_listening.erase(s);
	}
	{
		std::lock_guard<std::mutex> l(g_net_lock);
		for (auto it = g_peers.begin(); it != g_peers.end();) it = it->first.s == s ? g_peers.erase(it) : std::next(it);
	}
	return closesocket(s);
}

// --- did the person just do something? --------------------------------------
// Browsers let a page open a window only right after a click. The same works here: these
// messages come from Windows, and a script can't make one.
static std::atomic<ULONGLONG> g_touched{ 0 }, g_pasted{ 0 };
static void seen(const MSG *m) {
	if (!m) return;
	ULONGLONG now = GetTickCount64();
	switch (m->message) {
		case WM_KEYDOWN: case WM_SYSKEYDOWN:
			g_touched = now;
			if ((m->wParam == 'V' && GetKeyState(VK_CONTROL) < 0) || (m->wParam == VK_INSERT && GetKeyState(VK_SHIFT) < 0)) g_pasted = now;
			break;
		case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_RBUTTONUP: g_touched = now;
	}
}
static BOOL WINAPI h_PeekMessageW(LPMSG m, HWND w, UINT a, UINT b, UINT r) { BOOL ok = PeekMessageW(m, w, a, b, r); if (ok) seen(m); return ok; }
static BOOL WINAPI h_GetMessageW(LPMSG m, HWND w, UINT a, UINT b) { BOOL ok = GetMessageW(m, w, a, b); if (ok > 0) seen(m); return ok; }
static bool just(std::atomic<ULONGLONG> &when, ULONGLONG ms) { ULONGLONG t = when; return t && GetTickCount64() - t <= ms; }

// Whether a link may open right now. If not, the program outside asks, and opens it itself.
static bool link_opens(const wstring &url) {
	if (g_doors == Doors::off) return true;
	wstring s = lower(url);
	bool shop = starts(s, L"steam://store/") || starts(s, L"steam://openurl/https://") || starts(s, L"steam://url/");
	bool plain = starts(s, L"https://") || shop;
	// One link for each click or key.
	if (plain && just(g_touched, 1500)) { g_touched = 0; return true; }
	string what = clean(utf8(url));
	if (g_doors == Doors::tell) { ask("link", what); return true; }
	{
		std::lock_guard<std::mutex> l(g_door_lock);
		tell_outside("LINK\tlink\t" + what);
	}
	note_door("link", for_log("link", what));
	return false;
}

// --- clipboard, screen, microphone --------------------------------------------
static HANDLE WINAPI h_GetClipboardData(UINT format) {
	if (g_doors != Doors::off && !just(g_pasted, 1000) && ask("clipboard", "read") != Answer::yes) { SetLastError(ERROR_ACCESS_DENIED); return nullptr; }
	return GetClipboardData(format);
}
static std::set<HDC> g_screens;
static HDC WINAPI h_GetDC(HWND w) {
	HDC d = GetDC(w);
	std::lock_guard<std::mutex> l(g_door_lock);
	if (!w || w == GetDesktopWindow()) g_screens.insert(d); else g_screens.erase(d);
	return d;
}
static int WINAPI h_ReleaseDC(HWND w, HDC d) { { std::lock_guard<std::mutex> l(g_door_lock); g_screens.erase(d); } return ReleaseDC(w, d); }
static bool hides_screen(HDC d) {
	if (g_doors == Doors::off) return false;
	{ std::lock_guard<std::mutex> l(g_door_lock); if (!g_screens.count(d)) return false; }
	return ask("screen", "picture") != Answer::yes;
}
// A black picture, because the engine expects one.
static BOOL WINAPI h_BitBlt(HDC to, int x, int y, int w, int h, HDC from, int fx, int fy, DWORD rop) {
	if (hides_screen(from)) return BitBlt(to, x, y, w, h, nullptr, 0, 0, BLACKNESS);
	return BitBlt(to, x, y, w, h, from, fx, fy, rop);
}
static COLORREF WINAPI h_GetPixel(HDC d, int x, int y) { return hides_screen(d) ? 0 : GetPixel(d, x, y); }

typedef HRESULT(WINAPI *EnumEndpoints)(IMMDeviceEnumerator *, EDataFlow, DWORD, IMMDeviceCollection **);
typedef HRESULT(WINAPI *DefaultEndpoint)(IMMDeviceEnumerator *, EDataFlow, ERole, IMMDevice **);
static EnumEndpoints was_enum;
static DefaultEndpoint was_default;
// The table is shared with Steam and others in this process, so only the engine is asked.
static bool from_engine(void *back) {
	auto base = (BYTE *)GetModuleHandleW(nullptr);
	auto nt = (IMAGE_NT_HEADERS64 *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
	return back >= base && back < base + nt->OptionalHeader.SizeOfImage;
}
static HRESULT WINAPI h_enum(IMMDeviceEnumerator *t, EDataFlow f, DWORD m, IMMDeviceCollection **o) {
	if (f != eRender && from_engine(__builtin_return_address(0)) && ask("microphone", "use") != Answer::yes) return E_ACCESSDENIED;
	return was_enum(t, f, m, o);
}
static HRESULT WINAPI h_default(IMMDeviceEnumerator *t, EDataFlow f, ERole r, IMMDevice **o) {
	if (f != eRender && from_engine(__builtin_return_address(0)) && ask("microphone", "use") != Answer::yes) return E_ACCESSDENIED;
	return was_default(t, f, r, o);
}
static HRESULT WINAPI h_CoCreateInstance(REFCLSID c, LPUNKNOWN u, DWORD x, REFIID i, LPVOID *o) {
	static const CLSID sound = { 0xBCDE0395, 0xE52F, 0x467C, { 0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E } };
	HRESULT r = CoCreateInstance(c, u, x, i, o);
	if (r != S_OK || !IsEqualGUID(c, sound) || g_doors == Doors::off) return r;
	std::lock_guard<std::mutex> l(g_door_lock);
	void **table = *(void ***)*o;
	DWORD old;
	if (table[3] != (void *)h_enum && VirtualProtect(table + 3, 16, PAGE_READWRITE, &old)) {
		was_enum = (EnumEndpoints)table[3]; was_default = (DefaultEndpoint)table[4];
		table[3] = (void *)h_enum; table[4] = (void *)h_default;
		VirtualProtect(table + 3, 16, old, &old);
	}
	return r;
}

static void open_doors() {
	wchar_t b[1024];
	auto setting = [&](const wchar_t *n) { return GetEnvironmentVariableW(n, b, 1024) ? lower(b) : wstring(); };
	wstring m = setting(L"DMM_DOORS");
	g_doors = m == L"ask" ? Doors::ask : m == L"off" ? Doors::off : Doors::tell;
	g_udp = setting(L"DMM_DOORS_UDP") == L"1";
	g_pipe = setting(L"DMM_DOORS_PIPE");
	g_net_file = setting(L"DMM_DOORS_NET");
	g_begun = GetTickCount64();
	read_ways(setting(L"DMM_DOORS_WAYS"));
	if (g_doors == Doors::off || (g_pipe.empty() && g_net_file.empty())) return;
	HMODULE me; // the game unloads its libraries while closing, and the thread would then run into nothing
	GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, (LPCWSTR)open_doors, &me);
	if (!g_pipe.empty()) std::thread(talk).detach();
	if (!g_net_file.empty()) std::thread([] { for (;; Sleep(2000)) write_ways(); }).detach();
}
