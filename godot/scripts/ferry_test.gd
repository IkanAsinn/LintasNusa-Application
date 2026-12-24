extends Node
## Queues for the ferry, drives aboard, crosses, and drives off on the other
## island. In parts that can run at the same time:
## godot --headless --path godot --fixed-fps 60 res://scenes/ferry_test.tscn -- --traffic=2 --part=queue
## The other parts are short, real, skip and travel. With --map it crosses
## from that region.

@onready var world: DriveWorld = $Drive/World

var _failures := 0
var _keys := {}
## Names of the map and the port on the other side.
var _map := ""
var _port := ""
## The longest real time between two frames since it was last set to zero.
## Without a graphics card and with --fixed-fps that is all work.
var _longest_ms := 0.0
var _last_usec := 0


func _process(_delta: float) -> void:
	var now := Time.get_ticks_usec()
	_longest_ms = maxf(_longest_ms, (now - _last_usec) / 1000.0)
	_last_usec = now


func _ready() -> void:
	world.use_language("id")
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(0.5)
	await _tap(KEY_ESCAPE)
	var part := "queue"
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--part="):
			part = a.trim_prefix("--part=")
	_map = world.ferry().other_map
	_port = world.ferry().other_port
	_check("there is another side", _map != "" and _port != "")
	await call("_" + part)
	print("ferry test, %s: %s" % [part, "passed" if _failures == 0 else "%d failed" % _failures])
	get_tree().quit(1 if _failures else 0)


## From the queue onto the deck, with keys only.
func _queue() -> void:
	world.park_in_port(-60.0, 420.0, 0.0)
	await _seconds(3.0)
	var f := world.ferry()
	_check("others wait in the port", f.others >= 4, f)
	_check("nobody stands in somebody else", f.room > 0.4, f.room)
	world.park_in_port(-16.5, 40.0, 0.0)
	await _seconds(1.0)
	_check("the yard is no wilderness", world.ferry().off_road < 0.01)
	_check("the car stands on it", absf(world.ferry().car.y - 3.7) < 0.1, world.ferry().car)
	_check("the queue is noticed", world.hud().message.contains("antrean"), world.hud().message)
	var least: float = f.room
	var waited := 0
	while world.ferry().gate != "Open" and waited < 150:
		await _seconds(1.0)
		waited += 1
		least = minf(least, world.ferry().room)
	f = world.ferry()
	_check("the others go first", f.gate == "Open" and waited > 15, [waited, f])
	print("      the player waits %d s behind %d others" % [waited, f.others])
	await _drive_aboard()
	f = world.ferry()
	_check("the car is aboard", absf(f.car.z) < 47.0 and absf(f.car.x) < 7.0 and f.car.y > 3.9, f)
	waited = 0
	while world.hud().menu_title == "" and waited < 90:
		await _seconds(1.0)
		waited += 1
		least = minf(least, world.ferry().room)
	f = world.ferry()
	_check("everybody has parked", f.aboard >= 7, f)
	_check("without touching", least > 0.2, least)
	_check("then one is asked how to cross", world.hud().menu_items.size() == 4, world.hud().menu_title)
	await _tap(KEY_ESCAPE)
	await _seconds(2.0)
	_check("no is an answer too", world.hud().menu_title == "" and not world.ferry().sailing)
	await _tap(KEY_F)
	_check("the menu of the car asks again", world.hud().menu_items[0] == "Berlayar", world.hud().menu_items)
	await _tap(KEY_F)
	await _tap(KEY_F)
	await _seconds(8.0)
	_check("the short version starts", world.ferry().sailing and world.ferry().knots > 0.1, world.ferry())
	_check("with the ramp up", not world.ferry().is_open)


## Steers through the yard over the link span by pressing the keys a player has.
func _drive_aboard() -> void:
	var line: Array[Vector2] = [Vector2(-16.0, -30.0), Vector2(-9.0, -20.0), Vector2(-1.0, -9.0), Vector2(-0.8, 12.0), Vector2(1.75, 32.0), Vector2(1.75, 130.0)]
	var stuck := 0.0
	while stuck < 40.0:
		stuck += 1.0 / Engine.physics_ticks_per_second
		var f := world.ferry()
		# Metres before the quay, and to the right.
		var here := Vector2(f.car.x, 72.0 - f.car.z)
		while line.size() > 1 and here.y > line[0].y - 5.0:
			line.pop_front()
		var way := line[0] - here
		var off := wrapf(atan2(way.x, way.y) - f.heading, -PI, PI)
		_key(KEY_D, off > 0.05)
		_key(KEY_A, off < -0.05)
		var speed: float = world.hud().speed_kmh
		# Behind whoever stands there already.
		var stop: bool = f.car.z < 30.0 or (f.car.z < 40.0 and f.ahead < 7.0)
		_key(KEY_W, not stop and speed < 9.0)
		_key(KEY_S, (stop and speed > 0.5) or speed > 13.0)
		if stop and speed <= 0.5:
			await _hold(KEY_SPACE, 2.0)
			break
		await get_tree().physics_frame
	for code: Key in [KEY_W, KEY_A, KEY_S, KEY_D]:
		_key(code, false)


## All of the short version, in the car and on deck.
func _short() -> void:
	await _board()
	var day: int = world.hud().day
	var hour: float = world.hud().hour
	world.cross("short")
	await _seconds(4.0)
	var at: Vector3 = world.ferry().car
	await _tap(KEY_F)
	await _tap(KEY_F)
	await _seconds(0.5)
	_check("one may get out", world.hud().mode == "foot", world.hud().mode)
	_check("onto the car deck", absf(world.ferry().player.y - 3.3) < 0.15, world.ferry().player)
	await _hold(KEY_W, 2.0)
	_check("and walk about", world.ferry().player.distance_to(at) > 1.0, world.ferry().player)
	# Up the stairs behind the door in the side, to the promenade and the top.
	world.stand_aboard(Vector3(8.35, 3.35, 14.3), 180.0)
	await _hold(KEY_W, 5.8)
	_check("the stairs lead to the passenger deck", absf(world.ferry().player.y - 8.9) < 0.6, world.ferry().player)
	await _hold(KEY_W, 6.2)
	_check("and on to the sun deck", absf(world.ferry().player.y - 11.9) < 0.3, world.ferry().player)
	world.stand_aboard(Vector3(8.6, 9.0, 0.0), 0.0)
	await _seconds(10.0)
	var there: Vector3 = world.ferry().player
	_check("who stands on the deck goes with the ship", there.distance_to(Vector3(8.6, 8.9, 0.0)) < 0.1, there)
	_check("which has left", world.ferry().knots > 0.5, world.ferry().knots)
	await _seconds(54.0)
	_check("then come the pictures", world.ferry().film and world.hud().mode == "film", world.hud().mode)
	_longest_ms = 0.0
	await _seconds(44.0)
	var f := world.ferry()
	_check("the ship is past the middle", f.share > 0.5 and f.sailing, f)
	_check("over the map of the other island", f.map == _map, f.map)
	print("      changing islands took %.1f ms, longest frame around it %.1f ms" % [f.switched_ms, _longest_ms])
	# It once read files and built all hills right here, for 50 ms and more.
	_check("without reading anything first", f.switched_ms < 15.0, f.switched_ms)
	await _seconds(6.0)
	_check("and the player is back on deck", world.hud().mode == "foot", world.hud().mode)
	there = world.ferry().player
	_check("where the player was", there.distance_to(Vector3(8.6, 8.9, 0.0)) < 0.1, there)
	_longest_ms = 0.0
	await _until_arrival(110)
	print("      longest frame up to the other port %.1f ms" % _longest_ms)
	_check("the hour is the same as after a real crossing", absf(_hours(day, hour) - 1.85) < 0.25, _hours(day, hour))
	_check("the walker is still aboard", absf(world.ferry().player.y - 8.9) < 0.15, world.ferry().player)
	await _drive_off()


## The long one: its first minutes, then what the menu leaves out.
func _real() -> void:
	await _board()
	var day: int = world.hud().day
	var hour: float = world.hud().hour
	world.cross("real")
	await _seconds(20.0)
	var f := world.ferry()
	_check("real time takes nearly two hours", f.left > 5400.0 and f.left < 7800.0, f.left)
	print("      %.0f minutes" % ((f.left + 20.0) / 60.0))
	_check("the corner tells how long", str(world.hud().nearby).contains("Tiba di"), world.hud().nearby)
	await _tap(KEY_R)
	await _seconds(0.5)
	_check("R leads nowhere at sea", world.ferry().sailing and absf(world.ferry().car.z) < 47.0)
	world.skip_crossing()
	await _seconds(3.0)
	f = world.ferry()
	_check("the other island comes near", f.map == _map and f.left < 101.0 and f.sailing, f)
	await _until_arrival(110)
	_check("and it is as late as it should be", absf(_hours(day, hour) - 1.85) < 0.25, _hours(day, hour))
	await _drive_off()


## Loading screen instead of a crossing.
func _skip() -> void:
	await _board()
	var day: int = world.hud().day
	var hour: float = world.hud().hour
	world.cross("skip")
	await get_tree().process_frame
	await get_tree().process_frame
	_check("the loading screen is up", not world.has_begun() and world.loading_progress() < 1.0)
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	var f := world.ferry()
	_check("the other island is there", f.map == _map and not f.sailing, f)
	_check("two hours later", absf(_hours(day, hour) - 1.85) < 0.25, _hours(day, hour))
	await _drive_off()


func _travel() -> void:
	var count: int = world.travel(0)
	_check("there are places to go to", count >= 3, count)
	while world.has_begun():
		await get_tree().process_frame
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	_check("the car is on a road", world.ferry().off_road < 0.01 and world.hud().altitude > 0.0, world.hud())
	var hour: float = world.hud().hour
	var day: int = world.hud().day
	count = world.travel(-1)
	world.travel(count - 1)
	while world.has_begun():
		await get_tree().process_frame
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	_check("the other island is among them", world.ferry().map == _map, world.ferry().map)
	_check("the car is on a road there", world.ferry().off_road < 0.01 and world.hud().altitude > 0.0, world.hud())
	_check("time has passed", _hours(day, hour) > 1.8, _hours(day, hour))
	await _hold(KEY_W, 4.0)
	_check("and it drives", world.hud().speed_kmh > 15.0, world.hud().speed_kmh)


func _board() -> void:
	world.park_on_deck(1.75, -20.0)
	await _seconds(2.0)
	world.load_ferry(7)
	_check("the deck is loaded", world.ferry().aboard == 7 and world.ferry().room > 0.25, world.ferry())
	await _tap(KEY_ESCAPE)


func _until_arrival(most: int) -> void:
	while world.ferry().sailing and most > 0:
		most -= 1
		await _seconds(1.0)
	var f := world.ferry()
	_check("the ship arrives", not f.sailing and f.port == _port, f)
	await _seconds(8.0)
	_check("and lets the ramp down", world.ferry().is_open)


## Whoever came along leaves, and so does the player.
func _drive_off() -> void:
	var least := 9.0
	var left := 150
	while world.ferry().leaving > 0 and left > 0:
		left -= 1
		least = minf(least, world.ferry().room)
		await _seconds(1.0)
	_check("the others drive off into the traffic", left > 0, world.ferry())
	_check("one after another", least > 0.2, least)
	if world.hud().mode == "foot":
		await _tap(KEY_R)
		await _seconds(0.3)
		await _tap(KEY_F)
		await _seconds(0.5)
	_check("the player is at the wheel", world.hud().mode == "car", world.hud().mode)
	_check("the deck is still under the car", absf(world.ferry().car.y - 4.0) < 0.1, world.ferry().car)
	# Straight on, over the ramp.
	var most := 30.0
	_key(KEY_W, true)
	while world.ferry().yard < 6.0 and most > 0:
		_key(KEY_W, world.hud().speed_kmh < 12.0)
		var f := world.ferry()
		var off := wrapf(atan2(-f.car.x, -40.0) - f.heading, -PI, PI)
		_key(KEY_D, off > 0.03)
		_key(KEY_A, off < -0.03)
		await _seconds(0.1)
		most -= 0.1
	for code: Key in [KEY_W, KEY_A, KEY_D]:
		_key(code, false)
	var f := world.ferry()
	_check("the car drives off over the ramp", f.yard >= 6.0 and absf(world.hud().altitude - 3.7) < 0.15, f)
	_check("onto firm ground", f.off_road < 0.01)


func _hours(day: int, hour: float) -> float:
	var v := world.hud()
	return (v.day - day) * 24.0 + v.hour - hour


func _check(what: String, good: bool, value: Variant = null) -> void:
	print("%s  %s" % ["ok  " if good else "FAIL", what])
	if not good:
		_failures += 1
		print("      ", value if value != null else world.ferry())


func _key(code: Key, down: bool) -> void:
	if _keys.get(code, false) == down:
		return
	_keys[code] = down
	var event := InputEventKey.new()
	event.physical_keycode = code
	event.pressed = down
	Input.parse_input_event(event)


func _hold(code: Key, seconds: float) -> void:
	_key(code, true)
	await _seconds(seconds)
	_key(code, false)
	await get_tree().process_frame


func _tap(code: Key) -> void:
	await _hold(code, 0.05)
	await _seconds(0.05)


func _seconds(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, true).timeout
