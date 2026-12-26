extends RefCounted

static func tof(x: float) -> float:
	return x / 500.0

static func drop(x: float, _cos_a := 1.0) -> float:
	return 4.9 * tof(x) * tof(x)

# With one argument more than the reader knows, as after an update. So it has to be left alone.
static func hold_mils(x: float, _zero: float, _wind: float) -> float:
	return x
