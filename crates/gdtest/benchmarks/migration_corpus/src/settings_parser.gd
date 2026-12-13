class_name SettingsParser
extends RefCounted

# Reads user settings. Bad input is reported with push_error(), odd input with
# push_warning(), as games do.


func parse_volume(text: String) -> int:
	if not text.is_valid_int():
		push_error("Invalid volume: '%s'" % text)
		return 0
	var volume := text.to_int()
	if volume > 100:
		push_warning("Volume %d clamped to 100" % volume)
	return mini(volume, 100)


# A bug left in on purpose: a zero `per_page` is a division by zero.
func page_count(items: int, per_page: int) -> int:
	@warning_ignore("integer_division")
	return (items + per_page - 1) / per_page
