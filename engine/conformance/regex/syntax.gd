extends RefCounted
## Characters, classes, repeats, anchors, options and newlines.

const Show = preload("show.gd")
const STEPS := ["characters", "classes", "types", "repeats", "anchors", "options", "newlines", "comments", "quotes", "verbs"]


func characters() -> void:
	Show.all([
		["abc", "abc", "xabcabc", "ab"],
		["a.c", "abc a\nc a\rc a.c"],
		["a\\.c", "abc a.c"],
		["\\x41\\x{42}\\103\\o{104}\\N{U+45}", "ABCDE"],
		["(*UTF)\\x41\\x{42}\\103\\o{104}\\N{U+45}", "ABCDE"],
		["\\t\\n\\r\\f\\e\\a", "\t\n\r\f\u001b\u0007"],
		["\\cA\\c[\\c?", "\u0001\u001b\u007f"],
		["\\x4", "\u0004", "4"],
		["\\x", "x"],
		["\\xg", "xg"],
		["\\x{}", "x{}"],
		["\\u0041", "A"],
		["a\\/b\\-c\\_", "a/b-c_"],
		["\\07\\10\\18", "\u0007\u0008\u00018"],
		["é+", "éé", "É"],
		["(?i)é+", "éÉ"],
		["😀", "a😀b"],
		["[😀é]", "a😀bé"],
		["a|b|", "abc"],
		["|a", "ba"],
		["a{,3}b", "ab aaab aaaab b"],
		["a{2", "a{2"],
		["a{2,3", "a{2,3"],
		["a{}", "a{}"],
		["a{,}", "a{,}"],
		["a{ 1, 2 }", "aaa"],
		["]}", "]}"],
		["\\N+", "ab\ncd"],
		["\\R", "\n\r\r\n\u000b\u000c"],
		["a\\Rb", "a\nb a\r\nb a\rb ab"],
		["\\X", "ab"],
		["(?s).", "\n"],
		["\\N{2}", "abc"],
	])


func classes() -> void:
	Show.all([
		["[abc]+", "xabcabx"],
		["[^abc]+", "xabcaby\n"],
		["[a-c-e]", "abcde-"],
		["[-a]", "a-b"],
		["[a-]", "a-b"],
		["[]a]", "]ab"],
		["[^]a]", "]ab"],
		["[\\]]", "]\\"],
		["[\\d-z]", "1-az"],
		["[a\\-z]", "a-mz"],
		["[\\w-]", "a- é"],
		["[[:alpha:]]+", "abC1é"],
		["[[:^alpha:]]+", "abC1é"],
		["[^[:alpha:][:digit:]]+", "ab 1-"],
		["[[:alnum:]]", "a1_ "], ["[[:ascii:]]", "aé\u007f\u0080"], ["[[:blank:]]", " \t\n"],
		["[[:cntrl:]]", "\u0001 \u007f"], ["[[:digit:]]", "09a"], ["[[:graph:]]", "a !\n"],
		["[[:lower:]]", "aA"], ["[[:print:]]", "a \n"], ["[[:punct:]]", "a!_~ $"],
		["[[:space:]]", " \t\n\u000b\u000c\ra"], ["[[:upper:]]", "aA"], ["[[:word:]]", "a_1-"],
		["[[:xdigit:]]", "afgAFG09"],
		["(?i)[[:lower:]]", "aA"],
		["(?i)[^a]", "aAb"],
		["(?i)[a-c]+", "abCABcd"],
		["[\\n\\t\\\\]", "\n\t\\n"],
		["[\\b]", "\bb"],
		["[a-\\x{63}]+", "abcd"],
		["[\\x{1F600}-\\x{1F610}]", "😀😐a😑"],
		["[é-ü]", "èéêü"],
		["(?i)[é-ü]", "ÈÉÊ"],
		["[[:a]", "[:ab"],
		["[[a]]", "[a] a]"],
		["[.*+?]", "a.*+?"],
		["[\\h]", " \t\n"], ["[\\v]", "\n\r "], ["[^\\h\\v]", " \na"],
		["[\\D5]", "a45"], ["[^\\D5]", "a45"], ["[\\W\\d]", "a1-"], ["[\\S ]", "a \t"],
		["[^\\x{100}-\\x{200}]", "aĀȀȁ"],
		["[\\Qa-c]\\E]", "a-bc]"],
		["[\\101-\\103]", "ABCD"],
		["[a-c&&b]", "ab&"],
		["[--a]", "-/09AZa"],
		["[!--]", "!+-."],
		["[[.]", "[."],
		["[a[:digit:]-]", "a1-"],
		["[\\E\\Qab\\E]", "ab"],
		["[\\N{U+41}]", "A"],
	])


func types() -> void:
	var text := "aZ_09 \t\n\r\u000b\u000c-é٣\u00a0\u2028\u3000\u0085"
	for type in ["d", "D", "w", "W", "s", "S", "h", "H", "v", "V", "N", "R", "X"]:
		Show.all([["\\" + type, text], ["\\" + type + "+", text], ["\\" + type + "{2}", text], ["\\" + type + "*?\\n", text]])
	for type in ["d", "D", "w", "W", "s", "S", "h", "H", "v", "V"]:
		Show.all([["[\\" + type + "]", text], ["[^\\" + type + "]", text]])


func repeats() -> void:
	Show.all([
		["a*", "aab"], ["a+", "aab"], ["a?", "aab"], ["a{2}", "aaaaa"], ["a{2,}", "aaaaa a"], ["a{1,2}", "aaaaa"], ["a{0}", "a"],
		["a*?", "aab"], ["a+?", "aab"], ["a??", "aab"], ["a{2,}?", "aaaaa"], ["a{1,2}?", "aaa"],
		["a*+a", "aaa"], ["a++b", "aab"], ["a?+a", "aa a"], ["a{1,2}+a", "aaa aa"], ["a{2}+a", "aaa"],
		["(ab)*", "ababa"], ["(ab)+", "ababa"], ["(ab)?", "ababa"], ["(ab){2}", "ababab"], ["(ab){1,2}?c", "ababc"],
		["(a|ab)(c|bcd)(d*)", "abcd"],
		["(a*)*", "aab"], ["(a*)+", "aab"], ["(a|b*)*c", "abbac"], ["(a?)*?b", "aab"],
		["(a|b){3}", "abab"], ["(a|b){2,3}?a", "ababa"], ["(?:a|b)*+b", "abab"], ["(a|b)++", "abab"],
		["(\\w)+", "abc"], ["(?:(a)|b)*", "ab"], ["(?:(a)|(b))+", "abba"],
		["<.*>", "<a><b>"], ["<.*?>", "<a><b>"], ["<[^>]*>", "<a><b>"],
		["^(a+)+$", "aaaaaaaaaaaaaaab", "aaaa"],
		["(a{2}){2}", "aaaaa"], ["(a{0,2}){3}b", "aaaab"], ["(){3}a", "a"], ["(a){0}b", "ab"], ["(a){0,1}b", "ab"],
		["(?:){5}x", "x"], ["(a*?)(a*)", "aaa"], ["(a|)+", "aab"], ["(?:a|)+b", "aab"],
		["x{65535}", "x"], ["(ab){0,}c", "ababc"],
		["\\bfoo\\b.*?\\bbar\\b", "foo x bar bar"],
		["(?:^|,)([^,]*)", "a,,b"],
		["(\\d{1,3})(?=(\\d{3})+$)", "1234567"],
	])


func anchors() -> void:
	Show.all([
		["^a", "aa\na"], ["a$", "a\na", "a\n", "a\n\n"], ["(?m)^a", "aa\na\n"], ["(?m)a$", "a\na\n"], ["(?m)^", "a\n\nb\n"], ["(?m)$", "a\n\nb\n"],
		["\\Aa", "aa\na"], ["a\\Z", "a\na\n"], ["a\\z", "a\na", "a\n"], ["\\Ga", "aaba"], ["(?m)\\Aa", "a\na"],
		["(?D)a$", "a"], ["\\ba", "a ba a"], ["a\\b", "ab a"], ["\\Ba", "a ba"], ["\\B", "ab c"], ["\\b", "ab c é"],
		["$^", "", "a"], ["^$", "", "\n"], ["(?m)^$", "a\n\nb"], ["a^b", "ab"], ["(?m)a\n^b", "a\nb"],
		["(?:^a|b)c", "acbc"], ["(^a)|b", "aab"], [".*a", "xa\nya"], ["(?s).*a", "xa\nya"], [".*?a", "xa\nya"],
	])


func options() -> void:
	Show.all([
		["(?i)abc", "ABC aBc"], ["a(?i)b", "aB AB"], ["a(?i:b)c", "aBc aBC"], ["(a(?i)b)c", "aBc aBC"], ["a(?i)b|c", "aB C"],
		["(?i)a(?-i)b", "Ab AB"], ["(?s)a.b", "a\nb"], ["(?-s)a.b", "a\nb"], ["(?x) a b # c\n c", "abc"], ["(?x)a\\ b[ ]c", "a b c"],
		["(?xx)[a b]", "a b"], ["(?xx) [ a - c ] ", "b -"], ["(?x-x)a b", "a b"], ["(?U)a+", "aaa"], ["(?U)a+?", "aaa"],
		["(?n)(a)(?<x>b)", "ab"], ["(?J)(?<x>a)|(?<x>b)", "ab"], ["(?^)a", "A"], ["(?i)(?^:a)b", "aB AB"], ["(?im-s)^a.", "A\nab"],
		["(?i)", "a"], ["(?:(?i)a|b)c", "Bc BC"], ["(?i:a|b)c", "Ac BC"], ["(?a)\\d", "1"], ["(?aD)\\d", "1"], ["(?aS)\\s", " "], ["(?aW)\\w", "a"],
		["(?aP)[[:alpha:]]", "a"], ["(?aT)[[:digit:]]", "1"], ["(?-a)\\d", "1"], ["(?x)a +", "aaa"], ["(?x)a (?#c) {2}", "aaa"], ["(?x)(?i) a", "A"],
		["(?i)ß", "ẞß"], ["(?i)k", "kK\u212a"], ["(?i)s", "sS\u017f"], ["(?i)[k]", "kK\u212a"], ["(?i)\\x{e9}", "éÉ"], ["(?i)я", "Яя"],
	])


func newlines() -> void:
	var text := "a\rb\nc\r\nd\u0085e\u2028f\u0000g\u000bh"
	for start in ["CR", "LF", "CRLF", "ANYCRLF", "ANY", "NUL"]:
		for pattern in [".+", "(?m)^.", "(?m).$", "\\N+", "a$", "h$", "\\R", "(?x)# x\rb", "(?s).", "(?m)^"]:
			Show.all([["(*" + start + ")" + pattern, text, "a\r\n", "a\r", "a\n", "\r\na"]])
	Show.all([
		["(*BSR_ANYCRLF)\\R", text], ["(*BSR_UNICODE)\\R", text], ["(*CRLF)(*BSR_ANYCRLF)\\R", text],
		["(*NOTEMPTY)a*", "baa"], ["(*NOTEMPTY_ATSTART)a*", "baa"], ["(*NO_START_OPT)a", "ba"], ["(*NO_AUTO_POSSESS)a+b", "aab"],
		["(*NO_JIT)a", "a"], ["(*NO_DOTSTAR_ANCHOR).*a", "ba"],
	])


func comments() -> void:
	Show.all([
		["a(?#b)c", "ac"], ["a(?#b)+", "aa"], ["(?x)a#b\nc", "ac"], ["(?x)a#b", "a"], ["(?x)[#]", "#"], ["(?x)\\#", "#"],
		["(?#)", "a"], ["a#b", "a#b"], ["(?x: a b )c d", "abc d"], ["(?x)a\t\u000b\u000c\n\rb", "ab"],
	])


func quotes() -> void:
	Show.all([
		["\\Qa.b\\E.", "a.bc"], ["\\Qa.b", "a.b"], ["a\\E\\Eb", "ab"], ["\\Qab\\E+", "abb"], ["\\Q\\E+a", "+a"], ["\\Qa\\E\\Qb\\E", "ab"],
		["a\\Q\\E+", "aa"], ["\\Q\\n\\E", "\\n"], ["(?x)\\Qa b\\E", "a b"], ["\\Q😀.\\E", "😀."], ["a\\Q{2}\\E", "a{2}"],
	])


func verbs() -> void:
	Show.all([
		["a(*ACCEPT)b", "ab a"], ["(a(*ACCEPT)b)c", "ab"], ["a+(*FAIL)", "aaa"], ["a(*F)|b", "ab"], ["a+(*COMMIT)b", "aac aab"],
		["a+(*PRUNE)b", "aac aab"], ["a+(*SKIP)b", "aac aab"], ["aaa(*SKIP)(*F)|.", "aaab"], ["(?:a(*COMMIT)b|ac)", "ac", "ab"],
		["(?:a(*PRUNE)b|ac)", "ac"], ["(?=a(*COMMIT)b)ab|ac", "ac"], ["(?!a(*COMMIT)b)ac|cd", "ac"], ["(?>a(*PRUNE)b)|ac", "ac"],
		["\\d+(*SKIP)x|\\d", "123 4x"], ["(a|b(*ACCEPT))+c", "abx"], ["(?:(*ACCEPT))a", "b"], ["\"[^\"]*\"(*SKIP)(*F)|\\w+", "a \"b c\" d"],
		["(a|b)?(?1)(?<=a(*COMMIT)b?|)", "aabba B1 a"], ["(a(*COMMIT)b|a)?(?1)c", "aac abac"], ["(?<=(*ACCEPT)?)a", "ba"], ["(?<=(*ACCEPT)+)a", "ba"], ["(?<!(*ACCEPT)*?)", "a"],
		["(?<=(*ACCEPT)|b)a", "aba"], ["(?<=b(*ACCEPT)a)a", "aba"],
	])
