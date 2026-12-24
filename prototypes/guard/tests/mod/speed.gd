extends Node
var mod_dir := ""
func time(name: String, n: int, f: Callable) -> void:
	var best := 1e9
	for k in 5:
		var t := Time.get_ticks_usec()
		for i in n: f.call()
		best = minf(best, float(Time.get_ticks_usec() - t) / n)
	print("RESULT us_", name, " %.2f" % best)
func run() -> void:
	var p := mod_dir + "/speed.gd"
	time("nothing", 20000, func(): pass)
	time("file_exists", 300, func(): FileAccess.file_exists(p))
	time("open_and_read", 300, func(): FileAccess.get_file_as_string(p))
	time("list_folder", 100, func(): DirAccess.get_files_at(mod_dir))
	time("save_file", 100, func(): FileAccess.open("user://a.txt", FileAccess.WRITE).store_string("x"))
	var a := PacketPeerUDP.new(); var b := PacketPeerUDP.new(); b.bind(25850, "127.0.0.1"); a.set_dest_address("127.0.0.1", 25850)
	var x := PackedByteArray(); x.resize(1000)
	time("packet_there", 2000, func(): a.put_packet(x); b.get_packet())
	var host := ENetMultiplayerPeer.new(); var guest := ENetMultiplayerPeer.new()
	host.create_server(25851); guest.create_client("127.0.0.1", 25851)
	for i in 60: host.poll(); guest.poll(); await get_tree().process_frame
	time("match_turn_20_packets", 200, func():
		for i in 20: guest.put_packet(x)
		guest.poll(); host.poll()
		while host.get_available_packet_count(): host.get_packet())
	time("empty_poll", 3000, func(): host.poll())
