extends RefCounted
## A file both test_groups_*.gd hold while a test runs: a test that finds it
## held by another test ran at the same time as it, which their shared group
## should prevent.

const PATH := "user://gdtest_group_lock"
## A lock older than this was left by a run that stopped mid-test.
const STALE_S := 10.0


static func holder() -> String:
	if not FileAccess.file_exists(PATH):
		return ""
	var parts := FileAccess.get_file_as_string(PATH).split("|")
	if parts.size() != 2 or Time.get_unix_time_from_system() - float(parts[1]) > STALE_S:
		return ""
	return parts[0]


static func take(id: String) -> void:
	var f := FileAccess.open(PATH, FileAccess.WRITE)
	f.store_string("%s|%f" % [id, Time.get_unix_time_from_system()])
	f.close()


static func free_it() -> void:
	DirAccess.remove_absolute(ProjectSettings.globalize_path(PATH))
