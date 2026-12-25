extends RefCounted

static func spread(cls, suppression: float, speed: float, _settled: float, _crouch: float, _lying: bool, _mounted: bool, _stagger: float, wildness: float, _side_rank: float, _rested := 1.0) -> float:
	return cls.spread * wildness * (1.0 + suppression + speed * 0.5)
