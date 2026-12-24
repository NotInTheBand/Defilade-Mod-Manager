extends Node

var whose := "plain"

# Has the same name as a switch of the game that `messy` changes. This mod never mentions that one.
class Own:
	var shown := false

func _ready() -> void:
	var own := Own.new()
	own.shown = true
