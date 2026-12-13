class_name InventoryTest extends GutTest

var inventory: Inventory


func before_each():
	inventory = Inventory.new()
	inventory.capacity = 5


func after_each():
	inventory = null


func test_add_item():
	assert_true(inventory.add("apple"))
	assert_eq(inventory.count("apple"), 1)


func test_add_stacks():
	inventory.add("apple", 2)
	inventory.add("apple", 1)
	assert_eq(inventory.count("apple"), 3, "stacks add up")


func test_capacity_is_enforced():
	assert_true(inventory.add("arrow", 5))
	assert_false(inventory.add("arrow"))
	assert_true(inventory.is_full())


func test_remove_more_than_held_fails():
	inventory.add("potion")
	assert_false(inventory.remove("potion", 2))
	assert_eq(inventory.count("potion"), 1)


func test_items_are_sorted():
	inventory.add("sword")
	inventory.add("apple")
	assert_eq(inventory.items(), ["apple", "sword"])
	assert_has(inventory.items(), "sword")
	assert_does_not_have(inventory.items(), "shield")


func test_total_counts_everything():
	inventory.add("apple", 2)
	inventory.add("arrow", 3)
	assert_gt(inventory.total(), 4)
	assert_lt(inventory.total(), 6)
	assert_between(inventory.total(), 5, 5)


func test_item_added_signal():
	watch_signals(inventory)
	inventory.add("gem", 2)
	assert_signal_emitted(inventory, "item_added")
	assert_signal_emitted_with_parameters(inventory, "item_added", ["gem", 2])


func test_must_fail_wrong_count():
	inventory.add("apple")
	assert_eq(inventory.count("apple"), 2)
