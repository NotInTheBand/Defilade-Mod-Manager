extends Node
# Stands in for the game's main object, with what DefiladeSE reads to tell a match.

var arena = null
var cfg = null
var _menu_backdrop := false
var _menu_in_match := false
var match_over := false
var net_game: Node
