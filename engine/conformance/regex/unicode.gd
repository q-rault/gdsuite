extends RefCounted
## Texts beyond ASCII, with and without `(*UTF)` and `(*UCP)`.

const Show = preload("show.gd")
const STEPS := ["types", "properties", "cases", "clusters", "surveys"]
const TEXT := "aÉ9٣ _-\u00a0\u0301Ωǅ中אʰ😀€\u200d\ue000"


func types() -> void:
	for start in ["", "(*UTF)", "(*UCP)", "(*UTF)(*UCP)"]:
		for one in [
			"\\d", "\\w", "\\s", "\\b", "\\B", "\\h", "\\v", "[\\d]", "[\\w]", "[^\\w]", "[\\s]", "[\\D]", "[[:alpha:]]", "[[:lower:]]", "[[:upper:]]", "[[:digit:]]",
			"[[:alnum:]]", "[[:space:]]", "[[:punct:]]", "[[:graph:]]", "[[:print:]]", "[[:word:]]", "[[:cntrl:]]", "[[:blank:]]", "[[:xdigit:]]", "[[:ascii:]]", "[^[:alpha:]]", ".", "\\w+",
			"(?a)\\w", "(?aW)\\w\\d", "(?aD)\\d", "(?aT)[[:digit:]]", "(?aP)[[:alpha:]]",
		]:
			Show.all([[start + one, TEXT]])


func properties() -> void:
	for one in [
		"L", "Ll", "Lu", "Lt", "Lm", "Lo", "L&", "Lc", "N", "Nd", "Nl", "No", "P", "Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po", "S", "Sc", "Sk", "Sm", "So",
		"Z", "Zs", "Zl", "Zp", "C", "Cc", "Cf", "Co", "Cs", "Cn", "M", "Mn", "Mc", "Me", "Any", "Xan", "Xps", "Xsp", "Xuc", "Xwd",
		"Greek", "Latin", "Han", "Hebrew", "Arabic", "Cyrillic", "Common", "Inherited", "greek", "Grek", "sc:Greek", "scx:Greek", "Script=Latin", "Script_Extensions:Arab", "sc=Zyyy",
		"Alphabetic", "Uppercase", "Lowercase", "White_Space", "Emoji", "ASCII", "Hex_Digit", "ID_Start", "IDS", "Dash", "Emoji_Presentation", "EPres", "Math",
		"bidi_class:L", "bc:EN", "bc=AL", "Bidi_Class=ON", "Bidi_Control", "Bidi_Mirrored", "^L", " L u ", "l-u", "white space",
	]:
		Show.all([["\\p{" + one + "}", TEXT], ["(?i)[^\\p{" + one + "}]", TEXT], ["\\P{" + one + "}+", TEXT]])
	Show.all([["\\pL\\PL", TEXT], ["\\pN+", TEXT], ["[\\pL\\d]+", TEXT], ["(?i)\\p{Lu}", "aAbB"], ["(?i)\\p{Lt}", "aAǅ1"]])


func cases() -> void:
	for start in ["", "(*UTF)", "(*UCP)"]:
		for one in ["ß", "ẞ", "k", "\u212a", "s", "\u017f", "σ", "Σ", "ς", "ǆ", "ǅ", "é", "É", "i", "I", "İ", "ı", "µ", "ÿ", "Ÿ", "θ", "я", "ꭰ", "Ꭰ", "𐐀", "\\xe9", "[à-ý]", "[^é]", "[α-ω]", "[a-z]", "(é|k)\\1"]:
			Show.all([[start + "(?i)" + one, "ßẞkK\u212asS\u017fσΣςǆǅǄéÉiIİıµμΜÿŸθϑΘяЯᎠꭰ𐐀𐐨ééÉkK"]])


func clusters() -> void:
	var text := "e\u0301x\r\n\n가각\u1100\u1161\u11a8🇫🇷🇩🇪🇪👨\u200d👩\u200d👧👍🏽क्षिa\u200db\u0600c"
	for start in ["", "(*UTF)"]:
		Show.all([[start + "\\X", text], [start + "\\X{2}", text], [start + "\\X+?x", text], [start + "(?<=\\x{301})\\X", text]])


## The characters of every kind, as sums: a wrong table would show here.
func surveys() -> void:
	for range_of in [[0, 0x800], [0x800, 0x3100], [0xa000, 0xab80], [0xf900, 0xfffe], [0x10000, 0x10800], [0x1d000, 0x1d800], [0x1f000, 0x1fb00]]:
		var codes := PackedInt32Array(range(range_of[0], range_of[1]))
		codes.append(0)
		if range_of[0] == 0:
			codes = codes.slice(1)
		var text := ""
		for code in codes:
			if code:
				text += String.chr(code)
		for pattern in [
			"\\p{L}", "\\p{Lu}", "\\p{Ll}", "\\p{M}", "\\p{N}", "\\p{P}", "\\p{S}", "\\p{Z}", "\\p{Cn}", "\\p{Cf}", "\\p{Latin}", "\\p{scx:Deva}", "\\p{Common}", "\\p{Inherited}",
			"\\p{Alphabetic}", "\\p{Emoji}", "\\p{ID_Continue}", "\\p{bc:R}", "\\p{bc:NSM}", "\\p{Extended_Pictographic}", "\\p{Math}", "\\X", "(*UCP)\\w", "(*UCP)\\s", "(*UCP)[[:punct:]]",
			"(*UCP)[[:print:]]", "(?i)[\\p{Lu}\\x{3b1}]", "(*UCP)(?i)(.)(?=\\1)",
		]:
			var sum := 0
			var count := 0
			for found in RegEx.create_from_string(pattern).search_all(text):
				count += 1
				sum = (sum * 31 + found.get_start() * 7 + found.get_end()) % 1000000007
			print("%x %s %d %d" % [range_of[0], pattern, count, sum])
