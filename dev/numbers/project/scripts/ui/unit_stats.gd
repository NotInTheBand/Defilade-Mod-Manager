extends RefCounted

static func hit_chance(spread: float, d: float, _cap := Vector3.ZERO) -> float:
	return minf(1.0, 0.5 / (spread * maxf(d, 1.0)))
