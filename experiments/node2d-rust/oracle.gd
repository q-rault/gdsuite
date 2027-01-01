extends SceneTree

var groups: Array[Node2D] = []
var actors: Array[Node2D] = []
var markers: Array[Node2D] = []
var velocities: Array[Vector2] = []


func _initialize() -> void:
    run.call_deferred()


func build(count: int, seed: int) -> void:
    for i in count:
        if i % 16 == 0:
            var g := groups.size()
            var group := Node2D.new()
            group.position = Vector2(g, -g)
            group.scale = Vector2(2 if g % 2 == 0 else -1, 0.5)
            root.add_child(group)
            groups.append(group)
        var actor := Node2D.new()
        actor.position = Vector2((i * 17 + seed) % 65 - 32, (i * 31 + seed) % 65 - 32)
        actor.scale = Vector2(1, 2)
        groups.back().add_child(actor)
        actors.append(actor)
        velocities.append(Vector2((i + seed) % 7 - 3, (i * 3 + seed) % 9 - 4) * 0.25)
        var marker := Node2D.new()
        marker.top_level = i % 11 == 0
        marker.position = Vector2(1, -2)
        actor.add_child(marker)
        markers.append(marker)


func simulate(ticks: int, trace: bool) -> int:
    var checksum := 0
    for tick in ticks:
        for group in groups:
            group.position += Vector2(0.5, -0.25)
        for i in actors.size():
            var actor := actors[i]
            var p := actor.position
            var v := velocities[i]
            if absf(p.x + v.x) > 32:
                v.x = -v.x
            if absf(p.y + v.y) > 32:
                v.y = -v.y
            velocities[i] = v
            actor.position = p + v
            var world := markers[i].global_position
            checksum = (checksum * 31 + int(world.x * 8) * 17 + int(world.y * 8)) & 2147483647
            if trace:
                var local := actor.position
                print("T ", tick, " ", i, " ", int(local.x * 8), " ", int(local.y * 8),
                    " ", int(v.x * 8), " ", int(v.y * 8), " ", int(world.x * 8), " ", int(world.y * 8))
    return checksum


func run() -> void:
    var args := OS.get_cmdline_user_args()
    var ticks := int(args[2])
    var trace := int(args[5]) == 1
    var driver: Variant = null
    if args.has("driver"):
        GDExtensionManager.load_extension("res://motion.gdextension")
        driver = ClassDB.instantiate("MotionDriver")
        if driver == null:
            quit(1)
            return
    print("V ", Engine.get_version_info().string, " ", Engine.get_version_info().hash)
    for k in (int(args[3]) + int(args[4])):
        build(int(args[0]), int(args[1]))
        if driver != null:
            driver.prepare(groups, actors, markers, velocities)
        var start := Time.get_ticks_usec()
        var checksum: int = simulate(ticks, trace) if driver == null else driver.simulate(ticks, trace)
        var elapsed := Time.get_ticks_usec() - start
        print("R ", k, " ", elapsed, " ", checksum)
        for group in groups:
            group.free()
        groups.clear()
        actors.clear()
        markers.clear()
        velocities.clear()
    quit()
