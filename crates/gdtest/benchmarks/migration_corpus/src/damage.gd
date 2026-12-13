class_name Damage
extends RefCounted

const CRIT_MULTIPLIER := 1.5


static func after_armor(amount: int, armor: int) -> int:
	return maxi(amount - armor, 1)


static func critical(amount: int) -> int:
	return int(round(amount * CRIT_MULTIPLIER))


static func falloff(amount: float, distance: float, max_range: float) -> float:
	if distance >= max_range:
		return 0.0
	return amount * (1.0 - distance / max_range)
