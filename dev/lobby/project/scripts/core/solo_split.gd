extends Node
# Stands in for the part that runs a solo battle in a process of its own.

static var i = null
static var on := false
static var is_child := false
var nonce := ""
var child_pid := 0
