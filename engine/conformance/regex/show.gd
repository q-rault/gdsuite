extends RefCounted
## What the suites share: every match of a pattern in some texts.


static func all(table: Array) -> void:
	for row: Array in table:
		var pattern: String = row[0]
		var regex := RegEx.create_from_string(pattern)
		print(var_to_str(pattern), " ", regex.is_valid(), " ", regex.get_group_count() if regex.is_valid() else -1)
		if regex.is_valid():
			for subject: String in row.slice(1):
				print("  ", var_to_str(subject), " ", found(regex, subject))


static func found(regex: RegEx, subject: String) -> String:
	var out := PackedStringArray()
	for match in regex.search_all(subject):
		var groups := PackedStringArray()
		for group in match.get_group_count() + 1:
			groups.append("%d-%d" % [match.get_start(group), match.get_end(group)])
		out.append(",".join(groups) + (str(match.names) if match.names else ""))
	return " ".join(out)
