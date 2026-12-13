extends GdUnitTestSuite

var inventory: Inventory


func before_test() -> void:
	inventory = Inventory.new()
	inventory.capacity = 5


func after_test() -> void:
	inventory = null


func test_add_item() -> void:
	assert_bool(inventory.add("apple")).is_true()
	assert_int(inventory.count("apple")).is_equal(1)


func test_add_stacks() -> void:
	inventory.add("apple", 2)
	inventory.add("apple", 1)
	assert_int(inventory.count("apple")).is_equal(3)


func test_capacity_is_enforced() -> void:
	assert_bool(inventory.add("arrow", 5)).is_true()
	assert_bool(inventory.add("arrow")).is_false()
	assert_bool(inventory.is_full()).is_true()


func test_items_are_sorted() -> void:
	inventory.add("sword")
	inventory.add("apple")
	assert_array(inventory.items()).contains_exactly(["apple", "sword"])
	# gdUnit4 6.x form: the expected values as separate arguments.
	assert_array(inventory.items()).contains_exactly("apple", "sword")
	assert_array(inventory.items()).has_size(2).not_contains(["shield"])


func test_total_counts_everything() -> void:
	inventory.add("apple", 2)
	inventory.add("arrow", 3)
	assert_int(inventory.total()).is_greater(4).is_less(6).is_between(5, 5)


func test_item_added_signal() -> void:
	monitor_signals(inventory)
	inventory.add("gem", 2)
	await assert_signal(inventory).is_emitted("item_added", "gem", 2)


func test_item_names() -> void:
	inventory.add("potion")
	assert_str(inventory.items()[0]).is_equal("potion").starts_with("pot").has_length(6)


func test_must_fail_wrong_count() -> void:
	inventory.add("apple")
	assert_int(inventory.count("apple")).is_equal(2)
