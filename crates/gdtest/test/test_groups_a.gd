extends GdTest
## In the shared_lock group through this annotation; test_groups_b.gd is in
## it through gdtest.toml. Their tests must never overlap.
## @group shared_lock

const Lock := preload("res://test/support/group_lock.gd")


func _hold(id: String) -> void:
	assert_eq(Lock.holder(), "", "another test of the group is running")
	Lock.take(id)
	OS.delay_msec(300)
	assert_eq(Lock.holder(), id, "another test of the group ran meanwhile")
	Lock.free_it()


func test_a_one() -> void:
	_hold("a_one")


func test_a_two() -> void:
	_hold("a_two")


func test_a_three() -> void:
	_hold("a_three")
