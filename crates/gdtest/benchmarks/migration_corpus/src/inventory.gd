class_name Inventory
extends RefCounted

signal item_added(item: String, count: int)

var capacity := 10
var _items := {}


func add(item: String, count := 1) -> bool:
	if total() + count > capacity:
		return false
	_items[item] = _items.get(item, 0) + count
	item_added.emit(item, count)
	return true


func remove(item: String, count := 1) -> bool:
	if _items.get(item, 0) < count:
		return false
	_items[item] -= count
	if _items[item] == 0:
		_items.erase(item)
	return true


func count(item: String) -> int:
	return _items.get(item, 0)


func total() -> int:
	var sum := 0
	for n in _items.values():
		sum += n
	return sum


func items() -> Array:
	var names := _items.keys()
	names.sort()
	return names


func is_full() -> bool:
	return total() >= capacity
