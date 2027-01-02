extends RefCounted
## Patterns that PCRE2 refuses, with the place it gives.

const STEPS := ["patterns", "nested", "big"]


func patterns() -> void:
	for pattern in [
		"\\", "a\\", "\\c", "\\cé", "\\y", "\\i", "\\L", "\\l", "\\U", "\\u", "\\N{name}", "\\N{U+110000}", "\\N{U+", "(*UTF)\\N{U+110000}", "a{2,1}", "a{65536}", "a{1,65536}",
		"[a", "[", "[]", "[^]", "[a\\", "[\\y]", "[\\B]", "[\\R]", "[\\X]", "[\\N]", "[z-a]", "[a-\\d]", "[\\d-a-z]", "[\\w-\\d]", "[[:x:]]", "[[:alpha:]-z]", "[[.a.]]", "[[=a=]]", "[:alpha:]", "[:x:]",
		"*", "+a", "?", "a**", "a*+*", "(*)", "(?)", "a|*", "^*", "\\b+", "{1}", "a{1}{2}", "a+++", "(?=a){2}", "(?i)*",
		"(", ")", "a)", "(a", "(?", "(?:", "(?a", "(?i", "(?z)", "(?iz)", "(?i-", "(?--i)", "(?^-i)", "(?<", "(?<a", "(?<a>", "(?<>a)", "(?<1a>b)", "(?<a-b>c)", "(?'a", "(?'a>b)", "(?P", "(?P<", "(?Px)", "(?P=a)", "(?P=a", "(?P>a)", "(?P>",
		"(?#", "(?#a", "(?=", "(?!a", "(?<=a", "(?<!", "(?>a", "(?|a",
		"(?<=a*)b", "(?<=a+)b", "(?<!a{2,})b", "(?<=\\X)b", "(?<=(a*))b", "(?<=a{1,300})b", "(?<=(?R))a", "(?<=.\\C)a", "(?<=(?1))(a*)", "(?<=(?1))(b|(?1)a)", "(?<=\\1)(a)", "(?<=(?|(a)|(bc))\\1)a",
		"\\1", "(a)\\2", "\\g1", "\\g{1}", "\\g{2}(a)", "\\g{-1}", "\\g-1", "\\g{0}", "\\g0", "\\g", "\\g{", "\\g{a", "\\g{}", "\\g{a}", "\\ga", "\\g<1>", "\\g<a>", "\\g<", "\\g<>", "\\g'1", "\\g{+1}", "\\g{99999999999}", "\\k", "\\k<a>", "\\k{a}", "\\k'a", "\\k<", "\\k<>", "\\ka", "\\k{}",
		"(?1)", "(?-1)", "(?+1)", "(?-0)", "(?+0)", "(?R", "(?1", "(?&a)", "(?&", "(?&)", "(?99999)", "(?1a)", "(a)(?-2)",
		"(?(1)a|b|c)", "(?(1)a)", "(?(", "(?(1", "(?(1)", "(?()a)", "(?(a)b)", "(?(<a>)b)", "(?(<a)b)", "(?(R1)a)", "(?(R&x)a)", "(?(DEFINE)a|b)", "(?(?a)b)", "(?(?:a)b)", "(?(VERSION)a)", "(?(VERSION>)a)", "(?(VERSION>=10.a)a)", "(?(VERSION=1.2.3)a)", "(?(0)a)", "(?(-1)a)", "(?(+2)a)(b)", "(?('a)b)",
		"(*", "(*X)", "(*FAIL", "(*ACCEPT", "(*MARK)", "(*FAIL:a", "(*ACCEPT)+", "(*UTF", "(*UTF )", "(*utf)", "(*xyz:a)", "(*pla)", "(*pla:", "(*pla", "a(*UTF)", "(*LF)(*X)", "(*:)", "(*F)*",
		"\\x{", "\\x{zz}", "\\x{1", "\\x{100000000}", "\\o", "\\o{", "\\o{8}", "\\o{}", "\\o{7", "\\x{ 41 }", "(*UTF)\\x{d800}", "(*UTF)\\x{110000}", "(*UTF)\\x{FFFFFFFF}", "(*UTF)[\\x{110000}]", "\\o{77777777777777}",
		"\\p", "\\p{", "\\p{L", "\\p{Foo}", "\\pX", "\\p{}", "\\p{^}", "\\p{sc:Foo}", "\\p{foo:L}", "\\p{bc:X}", "\\P", "\\pé", "\\p{L!}", "[\\p{Foo}]", "\\p{Script=}",
		"\\C", "(?=a\\K)", "(?<=\\Ka)b", "a\\Q", "\\Qa\\E*", "\\E*", "(?C)", "(?C1)a", "(?C256)", "(?C", "(?C'a", "(?Cx)", "(?C'a')b",
		"(?<aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa>a)",
		"(?|(?<a>x)|(?<b>y))", "é[", "😀(", "(?<a>b)(?<a>c)", "(?x)(", "(?x)a #b\n(", "(?x)[a #", "(?J", "a{1,2}{3}", "(?:a", "(?i:a", "(a|b", "(?<n>a)\\k<m>", "(?<n>a)(?&m)", "\\8", "\\9", "\\18", "[\\8]", "\\400", "(*UTF)é(",
	]:
		var regex := RegEx.create_from_string(pattern)
		print(var_to_str(pattern), " ", regex.is_valid())


func nested() -> void:
	for depth in [249, 250, 251]:
		print(depth, " ", RegEx.create_from_string("(".repeat(depth) + ")".repeat(depth)).is_valid())


func big() -> void:
	for pattern in ["(?:a{65535}){65535}", "(?<=" + "a".repeat(300) + ")b", "(?<=a{254})b", "(?<=a{255})b", "(?<=a{256})b", "(?<=a{1,255})b", "(?<=a{1,256})b", "(?<=(?:ab){1,127})c"]:
		print(pattern.left(20), " ", RegEx.create_from_string(pattern).is_valid())
