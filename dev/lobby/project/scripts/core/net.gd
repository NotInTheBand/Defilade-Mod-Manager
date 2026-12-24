extends Node
# Stands in for the game's connection. A real one between the copies, but it carries nothing.

static var session = null
static var role := 0
var bind_ip := ""
var clients := {}
var stage := 0
var _address := ""
var _peer: ENetMultiplayerPeer

func has_live_clients() -> bool:
	return role == 1 and not clients.is_empty()

func is_client() -> bool:
	return role == 2

func host(port: int) -> int:
	_peer = ENetMultiplayerPeer.new()
	if bind_ip != "":
		_peer.set_bind_ip(bind_ip)
	_peer.peer_connected.connect(func(id): clients[id] = {"stage": 4})
	_peer.peer_disconnected.connect(func(id): clients.erase(id))
	role = 1
	return _peer.create_server(port, 4)

func join(address: String, port: int) -> int:
	_peer = ENetMultiplayerPeer.new()
	_address = address
	role = 2
	stage = 1
	return _peer.create_client("127.0.0.1", port)

func stop() -> void:
	if _peer:
		_peer.close()
	_peer = null
	role = 0
	stage = 0
	clients.clear()

func _process(_delta: float) -> void:
	if _peer:
		_peer.poll()
