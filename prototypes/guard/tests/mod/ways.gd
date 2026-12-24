extends Node
# UDP the way matches use it, and the way a mod could.
var mod_dir := ""
const FAR := "198.51.100.7"
func say(n: String, v) -> void: print("RESULT ", n, " ", str(v).replace(" ", "_"))
func send(from: int, to: String, port: int, text := "x", wide := false) -> void:
	var u := PacketPeerUDP.new()
	if from: say("bind_%d" % from, u.bind(from) == OK)
	u.set_broadcast_enabled(wide); u.set_dest_address(to, port)
	for i in 4: u.put_packet(text.to_utf8_buffer()); await get_tree().create_timer(0.05).timeout
	say("answer_%s_%d_from_%d" % [to.replace(":", "_"), port, from], u.get_available_packet_count() > 0)
	u.close()
func run() -> void:
	var server := FAR # the names need a server of their own, tried outside this repository
	await send(25650, server, 3478)          # the game's own question
	await send(25660, server, 3478, "x".repeat(900)) # too much for that
	await send(25661, server, 3479)          # another port there
	await send(0, FAR, 8099)                 # a mod
	await send(0, "2001:db8::7", 8099)
	await send(0, "127.0.0.1", 8097)         # another program on this PC
	await send(25650, "255.255.255.255", 25651, "x", true)
	await send(25650, FAR, 8099)             # a typed player
	var up := UPNP.new(); say("router", up.discover(500))
	var t := StreamPeerTCP.new(); t.connect_to_host("2001:db8::7", 8099)
	for i in 30: t.poll(); await get_tree().process_frame
	say("tcp6", t.get_status() == StreamPeerTCP.STATUS_CONNECTED)
	# Somebody who joins by address speaks first and gets an answer.
	var host := ENetMultiplayerPeer.new(); var guest := ENetMultiplayerPeer.new()
	host.create_server(25650); guest.create_client("127.0.0.1", 25650)
	for i in 100: host.poll(); guest.poll(); await get_tree().process_frame
	say("match", guest.get_connection_status() == MultiplayerPeer.CONNECTION_CONNECTED)
	await get_tree().create_timer(3.0).timeout
