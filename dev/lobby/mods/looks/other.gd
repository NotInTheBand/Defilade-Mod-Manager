extends RefCounted

var host

func online() -> bool:
	return bool(host.call("is_online_mp"))
