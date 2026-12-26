extends RefCounted

const LETHAL := 1.5
const BLAST := 4.0
const DAMAGE := 60.0
const MIN_RANGE := 10.0

static func max_range() -> float:
	return 90.0

static func elevation_for(dist: float) -> float:
	return PI / 2.0 - 0.5 * asin(dist / max_range())

static func solve(from: Vector3, to: Vector3) -> Vector3:
	var d := from.distance_to(to)
	return Vector3(cos(elevation_for(d)), sin(elevation_for(d)), 0.0) * sqrt(9.8 * max_range())

static func time_of_flight(vel: Vector3, _drop := 0.0) -> float:
	return 2.0 * vel.y / 9.8
