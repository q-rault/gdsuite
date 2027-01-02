extends RefCounted
## Groups, references, assertions, conditions, recursion and names.

const Show = preload("show.gd")
const STEPS := ["groups", "names", "references", "looks", "behinds", "atomic", "conditions", "recursion", "numbers", "real"]


func groups() -> void:
	Show.all([
		["(a)(b)?(c)", "ac abc"], ["((a)(b))", "ab"], ["(?:a)(b)", "ab"], ["(?|(a)|(b)(c))(d)", "ad bcd"], ["(?|a(.)|b(.)(.))", "ax bxy"],
		["(a)|(b)", "ab"], ["((((((((((a))))))))))", "a"], ["()", "a"], ["(|a)b", "ab"], ["(a|b|)c", "ac c"], ["(?:(a)|b(c))+", "abca"],
		["(?|(?<x>a)|(?<x>b))(c)", "ac bc"],
	])
	print(RegEx.create_from_string("(a)".repeat(120)).search("a".repeat(130)).strings.size())


func names() -> void:
	for pattern in [
		"(?<a>x)(?<b>y)", "(?'a'x)(?P<b>y)", "(?<b>x)(?<a>y)", "(?<a>x)|(?<a>y)", "(?<a>x)?(?<a>y)", "(?<a_1>x)(?<A>y)", "(?<é>x)y",
		"(?<aa>x)(?<a>y)", "(?<long_name_of_a_group>x)y", "(?J)(?<n>x)(?<n>y)(?<m>)", "(?<b>x)(?<b>y)|(?<a>.)", "(*UTF)(?<é>x)(?<ü>y)",
	]:
		var regex := RegEx.create_from_string(pattern)
		print(pattern, " ", regex.is_valid())
		if regex.is_valid():
			print(regex.get_names(), regex.get_group_count())
			for subject in ["xy", "y", "z"]:
				var found := regex.search(subject)
				if found:
					print("  ", found.names, found.strings, var_to_str(found.get_string("a")), found.get_start("b"))


func references() -> void:
	Show.all([
		["(a|b)\\1", "aabbab"], ["(a)|\\1b", "ab b"], ["(a)?\\1b", "b aab ab"], ["(?<x>a|b)\\k<x>", "aabab"], ["(?<x>a)\\k'x'\\k{x}(?P=x)\\g{x}", "aaaaa"],
		["(a)(b)\\g1\\g{2}\\g-1\\g{-2}", "ababba"], ["(?i)(a)\\1", "aA"], ["(a)(?i)\\1", "aA"], ["(a)\\10", "a\u0008"], ["(a\\1?){3}", "aaaaaa"],
		["(.)(.)\\2\\1", "abba abab"], ["(\\w+) \\1", "the the cat cat"], ["(a*)\\1", "aaaaa"], ["(a*)\\1+", "aaaaab"], ["(?J)(?<n>a)|(?<n>b)\\k<n>", "abb a"],
		["(?J)(?:(?<n>a)|(?<n>b))\\k<n>", "aabbab"], ["(ab)\\1{2}", "abababab"], ["(?:(a)|b)\\1?", "aab"], ["\\g{+1}(a)", "aa"], ["(?:\\2b|(a)(c))+", "accb"],
		["(a)\\g{1}1", "aa1"], ["(?i)(é)\\1", "éÉ"],
	])


func looks() -> void:
	Show.all([
		["a(?=b)", "abac"], ["a(?!b)", "abac"], ["(?=(a))ab", "ab"], ["(?!(a)b)a(.)", "abac"], ["(?=a)", "aab"], ["(?=.*\\d)(?=.*[a-z]).{3,}", "ab1 abc"],
		["(?!)", "a"], ["(?=)", "a"], ["(?=a|b)+.", "ab"], ["(?=(a)|b)*.", "ab"], ["(*pla:a)a", "a"], ["(*positive_lookahead:a)a", "a"], ["(*nla:a).", "ab"],
		["(*negative_lookahead:a).", "ab"], ["(*plb:a)b", "ab"], ["(*positive_lookbehind:a)b", "ab"], ["(*nlb:a)b", "abb"], ["(*negative_lookbehind:a)b", "abb"],
		["(*atomic:a+)b", "aab"], ["(?*a+)a*b", "aab"], ["(*napla:a+)\\w", "ab"], ["(?<*a)b", "ab"], ["(*naplb:a)b", "ab"],
		["(*non_atomic_positive_lookahead:.*(b))\\w+\\1", "aabb"], ["\\A(?*.*\\b(\\w++))(?>.*?\\b\\1\\b){2}", "word1 word3 word2 word3"],
		["(?=(\\w+))\\1:", "abc:ab"], ["^(?:(?!ab).)*", "xxabx"],
	])


func behinds() -> void:
	Show.all([
		["(?<=a)b", "abcb"], ["(?<!a)b", "abcb"], ["(?<=ab|c)d", "abdcdbd"], ["(?<=a|bc)d", "adbcdcd"], ["(?<=^a)b", "abab"], ["(?<=\\d{3})a", "123a12a"],
		["(?<=(a))b", "ab"], ["(?<=a{1,3})b", "aaab b"], ["(?<=a?)b", "ab b"], ["(?<=ab?)c", "abc ac c"], ["(?<!ab?)c", "abc ac c"],
		["(?<=(?<!a)b)c", "abc bc"], ["(?<=(?=b).)c", "bc"], ["(?<=\\b)a", "a ba"], ["(?<=(\\w){2})c", "abc"], ["(?<=a|)b", "ab"],
		["(?<=(a|bb)\\1)c", "aac bbbbc abbc"], ["(?<=(?1))(a)", "aa"], ["(?<=\\R)a", "\na\r\na"], ["(?<=(?:ab){2})c", "ababc"], ["(?<=[a-c])d", "ad dd"],
		["(?<=a(?i)b)c", "aBc"], ["(?<!^)a", "aa"], ["(?<=a)(?<=a)b", "ab"], ["(?<=(?<n>a|b))\\k<n>", "aabb"],
	])


func atomic() -> void:
	Show.all([
		["(?>a+)b", "aab"], ["(?>a+)ab", "aab"], ["(?>a|ab)c", "abc ac"], ["(?>(a)|b)+", "aba"], ["(?>a*)(a)?", "aaa"], ["((?>a+)b)+c", "aababc"],
		["(a++|b)*c", "aabac"], ["(?>.*?a)b", "aab ab"],
	])


func conditions() -> void:
	Show.all([
		["(a)?(?(1)b|c)", "ab c b"], ["(a)?(?(1)b)", "ab b"], ["(?<n>a)?(?(<n>)b|c)", "ab c"], ["(?<n>a)?(?('n')b|c)", "ab c"], ["(?<n>a)?(?(n)b|c)", "ab c"],
		["(?(?=a)ab|cd)", "ab cd ac"], ["(?(?!a)cd|ab)", "ab cd"], ["(?(?<=x)a|b)", "xa b a"], ["(?(DEFINE)(?<d>\\d+))(?&d)-(?&d)", "12-345"],
		["(a)?(b)?(?(-1)c|d)", "abc ad bc"], ["(?(+1)x|(a))y", "ay"], ["(?(R)a|b)", "ab"], ["(?(1)a|b)(c)", "bc ac"], ["(\\()?a(?(1)\\))", "(a) a (a"],
		["(?(VERSION>=10.0)yes|no)", "yes no"], ["(?(VERSION=10.49)yes|no)", "yes no"], ["(?(VERSION>=11)yes|no)", "yes no"], ["^(?(?=.*b)a|c)", "ab", "ca"],
		["(?(?=(a))a|b)\\1?", "aab"], ["(a(?(R1)b|(?1)))", "aab"], ["(?<n>a(?(R&n)b|(?&n)))", "aab"],
	])


func recursion() -> void:
	Show.all([
		["\\((?:[^()]++|(?R))*\\)", "a(b(c)d)e(f"], ["(\\((?:[^()]|(?1))*\\))", "((a)(b))"], ["(?<p>\\((?:[^()]|(?&p))*\\))", "x(a(b))"],
		["^(?:((.)(?1)\\2|)|((.)(?3)\\4|.))$", "abcba", "abba", "abc"], ["(a|b(?1)c)", "bbacc a"], ["(?1)(a|b)", "ab"], ["(a)(?1)(?-1)(?+1)(b)", "aaabb"],
		["(a)\\g<1>\\g'1'", "aaa"], ["(?<x>a|b)\\g<x>", "ab"], ["(?P<x>a|b)(?P>x)", "ab"], ["(a*)(?1)b", "aaab"], ["((a)|b)(?1)\\2", "aba aaa"],
		["(?i:(a))(?1)", "AA Aa"], ["(a+)(?1)", "aaa"], ["(?:(a)|(?1)b)c", "abc ac"], ["((?i)a)(?1)b", "aAb"], ["(?0)?a", "aaa"],
		["(\\d+|\\((?1)(?:[+*-](?1))*\\))", "(1+(2*3)) 4"], ["(a(?=(?1)?)b?)+", "aabab"], ["(?(DEFINE)(a)(b))(?1)(?2)", "ab"],
	])


func numbers() -> void:
	Show.all([
		["(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\\10", "abcdefghijj"], ["(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\\11", "abcdefghij\t"], ["\\81", "81"], ["\\377", "ÿ"], ["\\0", "\u0000"],
		["\\400", "Ā"], ["a{0,0}b", "ab"], ["a{3,3}", "aaaa"], ["\\x{10FFFF}", "a"], ["\\x{110000}", "a"], ["\\x{FFFFFFFF}", "a"],
	])


func real() -> void:
	Show.all([
		["[\\w.+-]+@[\\w-]+\\.[\\w.]+", "mail bob.b+c@example.com, x@y"], ["^\\s+|\\s+$", "  a b  "], ["(?<key>\\w+)\\s*=\\s*(?<value>\"[^\"]*\"|\\S+)", "a = 1 b=\"x y\""],
		["#(?:[0-9a-fA-F]{3}){1,2}\\b", "#fff #123456 #12"], ["(\\d{4})-(\\d\\d)-(\\d\\d)", "on 2024-02-29."], ["\\[(/?)(\\w+)(?:=([^\\]]*))?\\]", "[b]x[/b][color=red]"],
		["(?m)^(#+)\\s*(.+?)\\s*$", "# One\n## Two  \ntext"], ["[A-Z]?[a-z]+|[A-Z]+(?![a-z])|\\d+", "parseHTTPRequest2"], ["(?<!\\\\)\\$\\{(\\w+)\\}", "a ${b} \\${c}"],
		["^(?:(?:25[0-5]|2[0-4]\\d|1?\\d?\\d)(?:\\.(?!$)|$)){4}$", "192.168.1.255", "1.2.3.256"], ["(['\"])(?:\\\\.|(?!\\1).)*\\1", "'a\\'b' \"c'd\""],
		["([a-z]+)://([^/:]+)(?::(\\d+))?(/\\S*)?", "see http://a.b:80/c?d and ws://x"], ["-?\\d+(?:\\.\\d+)?(?:[eE][+-]?\\d+)?", "1 -2.5 3e8 .5"],
	])
	print(RegEx.create_from_string("([a-z])([A-Z])").sub("someLongName", "$1_$2", true).to_lower())
	print(RegEx.create_from_string("(\\w+) (\\w+)").sub("hello big world", "$2 $1", true))
	print(RegEx.create_from_string("\\s+").sub(" a  b\n c ", " ", true), "|")
