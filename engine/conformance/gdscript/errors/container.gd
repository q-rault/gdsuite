# The errors of a PackedDataContainer.

func at(container: Variant, index: Variant):
	print("found ", container[index])

# A constant StringName is the name of a member.
func constant(container: Variant):
	print("found ", container["text"])
	print("found ", container[&"name"])

func typed(container: PackedDataContainer):
	print("found ", container["text"])
	print("found ", container[&"name"])

func test():
	var container: Variant = PackedDataContainer.new()
	print(container.size())
	print(container.pack(3), " ", container.pack("text"))
	print(container.pack([1, {"a": 1, 2: 3}]))
	at(container, 5)
	at(container, -1)
	at(container, "resource_name")
	at(container, "nothing")
	at(container, null)
	container.pack({&"name": 1, "size": 2, "text": 3})
	for index: Variant in [&"name", "name", "size", &"text"]:
		at(container, index)
	constant(container)
	typed(container)
	container.pack([1, {"a": 1, 2: 3}])
	var table = container[1]
	at(table, "b")
	at(table, &"b")
	at(table, "offset")
	at(table, 2.0)
	at(table, 1)
	at(table, "a")
	print("end")
