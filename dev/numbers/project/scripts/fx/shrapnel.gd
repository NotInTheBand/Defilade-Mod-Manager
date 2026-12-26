extends RefCounted

static func hit_chance(d: float, radius: float) -> float:
	return 0.2 if d <= radius else 0.2 * exp(radius - d)
