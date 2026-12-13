extends GdTest
## A file with before_all runs on one worker, in one instance, in order:
## each test sees what the ones before it did, whatever -j is.

var _ran: Array[String] = []
var _setup_count := 0
var _pid := 0


func before_all() -> void:
	_setup_count += 1
	_pid = OS.get_process_id()


func _step(name: String, before: Array[String]) -> void:
	assert_eq(_setup_count, 1, "before_all ran once")
	assert_eq(OS.get_process_id(), _pid, "same worker as before_all")
	assert_eq(_ran, before, "the earlier tests ran in this instance")
	_ran.append(name)


func test_1() -> void:
	_step("1", [])


func test_2() -> void:
	_step("2", ["1"])


func test_3() -> void:
	_step("3", ["1", "2"])


func test_4() -> void:
	_step("4", ["1", "2", "3"])


func test_5() -> void:
	_step("5", ["1", "2", "3", "4"])


func test_6() -> void:
	_step("6", ["1", "2", "3", "4", "5"])
