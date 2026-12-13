extends GdTest
## In the shared_lock group through `groups` in gdtest.toml;
## test_groups_a.gd is in it through its @group annotation.

const Lock := preload("res://test/support/group_lock.gd")


func _hold(id: String) -> void:
	assert_eq(Lock.holder(), "", "another test of the group is running")
	Lock.take(id)
	OS.delay_msec(300)
	assert_eq(Lock.holder(), id, "another test of the group ran meanwhile")
	Lock.free_it()


func test_b_one() -> void:
	_hold("b_one")


func test_b_two() -> void:
	_hold("b_two")


func test_b_three() -> void:
	_hold("b_three")
