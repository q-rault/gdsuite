extends RefCounted

# A service whose methods return objects, for gdUnit4's mock modes.

func profile(player_name: String) -> Resource:
	var found := Resource.new()
	found.resource_name = player_name
	return found

func score() -> int:
	return 10
