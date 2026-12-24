extends Node
# Stands in for the part that runs an online battle in a process of its own.

static var i = null
static var child := false
static var owner_joining := false
var active := false
var child_pid := 0
var nonce := ""
