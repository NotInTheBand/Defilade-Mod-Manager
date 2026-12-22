extends Node
# With --split, a battle says that it runs in a process of its own. It only stops when it is held.
static var on := "--split" in OS.get_cmdline_user_args()
static var is_child := false
static var i: Node
static var _held := false
var _sent_stop := false
static func joined() -> bool: return on and i != null
static func hold_for(_who: Object, stop: bool) -> void: _held = stop
func _ready() -> void: i = self
func _process(_delta: float) -> void: _sent_stop = _held
