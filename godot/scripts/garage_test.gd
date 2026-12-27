extends Node
## Changes the car in the garage, reads the map and takes a photo.
## godot --headless --path godot --fixed-fps 60 res://scenes/garage_test.tscn
## Without --headless the photo is really taken, and removed again.

const FILE := "user://raizan.txt"
const VEHICLE := "user://vehicle.txt"
const DRIVER := "user://driver.txt"
const LANGUAGE := "user://language.txt"

@onready var world: DriveWorld = $Drive/World

var _failures := 0


func _ready() -> void:
	world.use_language("id")
	# The player's own car comes back at the end.
	var own := FileAccess.get_file_as_string(FILE) if FileAccess.file_exists(FILE) else ""
	var chosen := FileAccess.get_file_as_string(VEHICLE) if FileAccess.file_exists(VEHICLE) else ""
	var person := FileAccess.get_file_as_string(DRIVER) if FileAccess.file_exists(DRIVER) else ""
	var spoken := FileAccess.get_file_as_string(LANGUAGE) if FileAccess.file_exists(LANGUAGE) else ""
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	# The third choice is the language; it asks again in the new one.
	for i in 2:
		await _tap(KEY_DOWN)
	await _tap(KEY_F)
	_check("the menu switches to English", world.hud().menu_items[0] == "Start driving", world.hud().menu_items[0])
	_check("and so does the help", world.help_text().contains("Space  handbrake"))
	await _tap(KEY_UP)
	await _tap(KEY_F)
	_check("and back again", world.hud().menu_items[0] == "Langsung jalan", world.hud().menu_items[0])

	await _tap(KEY_DOWN)
	await _tap(KEY_F)
	var v := world.hud()
	_check("the garage opens before the first metre", v.mode == "garage" and v.menu_items.size() > 15, v.mode)
	var height: float = v.altitude
	var turned: float = _camera().rotation.y
	await _seconds(1.0)
	_check("the camera goes around the car", absf(angle_difference(turned, _camera().rotation.y)) > 0.05)

	# The first row is the vehicle. The list goes around, motorcycles last.
	var first: String = v.menu_items[0]
	_check("the first row names the vehicle", first.contains("Raizan"), first)
	await _tap(KEY_LEFT)
	await _seconds(0.5)
	v = world.hud()
	_check("Left brings a motorcycle", v.menu_items[0].contains("Ryujin"), v.menu_items[0])
	_check("with only what fits on it", v.menu_items.size() < 14 and v.menu_swatches.size() == v.menu_items.size(), v.menu_items)
	for i in 3:
		await _tap(KEY_UP)
	_check("and Up skips the rest", world.hud().menu_selected == v.menu_items.size() - 3, world.hud().menu_selected)
	for i in 3:
		await _tap(KEY_DOWN)
	await _tap(KEY_RIGHT)
	await _seconds(0.5)
	_check("Right brings the car back", world.hud().menu_items[0] == first, world.hud().menu_items[0])
	await _own_horn()
	await _tap(KEY_DOWN)
	await _choose_driver()
	await _tap(KEY_DOWN)

	# Ready-made looks: the seventh is as low as it goes.
	for i in 6:
		await _press(JOY_BUTTON_DPAD_RIGHT)
	await _seconds(1.5)
	v = world.hud()
	_check("D-pad right changes the look", v.menu_items[2].contains("Geng langit"), v.menu_items[2])
	var lower: float = height - v.altitude
	_check("the car really sits lower", lower > 0.075 and lower < 0.105, lower)
	await _tap(KEY_DOWN)
	var color: String = world.hud().menu_items[3]
	await _tap(KEY_LEFT)
	_check("Left changes the paint", world.hud().menu_items[3] != color, color)
	color = world.hud().menu_items[3]
	await _number_plate()
	await _tap(KEY_ESCAPE)
	await _seconds(0.5)
	_check("Esc leaves the garage", world.hud().mode == "car")
	_check("the look is remembered", FileAccess.get_file_as_string(FILE).contains("Geng") == false and FileAccess.get_file_as_string(FILE).contains("Tiga tingkat"))
	_check("and so is the number", FileAccess.get_file_as_string(FILE).contains("Nomor plat = B 1234 WQF\n"))
	Input.parse_input_event(_key(KEY_W, true))
	await _seconds(4.0)
	_check("the changed car drives", world.hud().speed_kmh > 25.0, world.hud().speed_kmh)

	# Photo mode in the middle of it.
	var seen: Transform3D = _camera().global_transform
	await _tap(KEY_P)
	Input.parse_input_event(_key(KEY_W, false))
	await _seconds(0.1)
	v = world.hud()
	_check("the photo starts with the view the driver had", seen.basis.z.dot(_camera().global_transform.basis.z) > 0.99)
	_check("P stops time", v.mode == "photo", v.mode)
	var hour: float = v.hour
	var speed: float = v.speed_kmh
	var from: Vector3 = _camera().position
	await _hold(KEY_D, 1.0)
	_check("the photo camera flies", _camera().position.distance_to(from) > 2.0)
	var fov: float = _camera().fov
	await _hold(KEY_Z, 0.5)
	_check("Z zooms in", _camera().fov < fov - 5.0)
	await _tap(KEY_F)
	await _tap(KEY_B)
	_check("filter and blur are named", world.hud().prompt.contains("Cerah") and world.hud().prompt.contains("buram"), world.hud().prompt)
	await _tap(KEY_SPACE)
	await _seconds(0.5)
	var said: String = world.hud().message
	if DisplayServer.get_name() == "headless":
		_check("without a screen it says that no photo was taken", said.contains("tidak tersimpan"), said)
	else:
		var path := said.trim_prefix("Foto disimpan: ")
		var image := Image.load_from_file(path)
		_check("the photo is a file of the size of the screen", image != null and image.get_size() == Vector2i(get_viewport().get_texture().get_size()), said)
		DirAccess.remove_absolute(path)
	_check("time stood still", is_equal_approx(world.hud().hour, hour))
	await _tap(KEY_P)
	await get_tree().physics_frame
	v = world.hud()
	_check("the car goes on as fast as before", v.mode == "car" and absf(v.speed_kmh - speed) < 4.0, [v.speed_kmh, speed])

	# The map.
	var lines := world.map_lines()
	_check("the map has roads and stops", lines.roads.size() >= 3 and lines.stops.size() > 3, [lines.roads.size(), lines.stops.size()])
	var nearest := INF
	for road: Dictionary in lines.roads:
		for i in range(1, road.points.size()):
			var p := Geometry2D.get_closest_point_to_segment(v.map_at, road.points[i - 1], road.points[i])
			nearest = minf(nearest, p.distance_to(v.map_at))
	_check("the player is on a road of it", nearest < 25.0, nearest)
	var at: Vector2 = v.map_at
	await _hold(KEY_W, 2.0)
	v = world.hud()
	var step: Vector2 = v.map_at - at
	_check("and moves the way the arrow points", step.length() > 10.0 and step.normalized().dot(Vector2.UP.rotated(v.map_yaw)) > 0.95, step)
	await _tap(KEY_N)
	_check("N opens the big map", world.hud().map_big)

	_put_back(FILE, own)
	_put_back(VEHICLE, chosen)
	_put_back(DRIVER, person)
	_put_back(LANGUAGE, spoken)
	print("garage test: %s" % ("passed" if _failures == 0 else "%d failed" % _failures))
	get_tree().quit(1 if _failures else 0)


## The second row. Everyone has one body, one seat and one gear lever.
func _choose_driver() -> void:
	var cabin: Node = world.find_child("Cabin", true, false)
	var car := cabin.get_parent()
	var first: String = world.hud().menu_items[1]
	_check("the second row is the driver", first.begins_with("Sopir:"), first)
	var seen := {}
	for i in 5:
		await _tap(KEY_RIGHT)
		await _seconds(0.1)
		seen[world.hud().menu_items[1]] = true
		var people := car.find_children("Driver*", "Node3D", false, false).size()
		var levers := cabin.get_children().filter(func(n: Node) -> bool: return n is MeshInstance3D).size()
		if people != 1 or levers != 1:
			_check("the old driver got out", false, [people, levers])
	_check("five people can drive", seen.size() == 5, seen.keys())
	_check("and the list goes around", world.hud().menu_items[1] == first, world.hud().menu_items[1])
	await _tap(KEY_LEFT)
	_check("the choice is remembered", FileAccess.get_file_as_string(DRIVER) == "trucker" or first != "Sopir:  ‹ Abang berkaus biru ›", FileAccess.get_file_as_string(DRIVER))
	await _seconds(0.7)
	var face: Vector3 = (car.find_child("Driver", false, false) as Node3D).global_position + Vector3.UP * 0.6
	_check("the camera looks at the driver from near", _camera().global_position.distance_to(face) < 2.8, _camera().global_position.distance_to(face))


## The horn is the third row from the end, and the player's file its last option.
## W, Q, F and Space do something else in the garage when nothing is typed.
func _number_plate() -> void:
	var row: int = world.hud().menu_selected
	while not world.hud().menu_items[world.hud().menu_selected].begins_with("Nomor plat"):
		await _tap(KEY_DOWN)
	var at: int = world.hud().menu_selected
	await _tap(KEY_ENTER)
	_check("Enter opens the number plate", world.hud().menu_items[at].contains("|"), world.hud().menu_items[at])
	for letter in "b 1234 wqfx":
		await _type(letter)
	await _tap(KEY_BACKSPACE)
	var v := world.hud()
	_check("letters are typed and not obeyed", v.mode == "garage" and v.menu_selected == at and v.menu_items[at].contains("B 1234 WQF|"), v.menu_items[at])
	await _tap(KEY_ENTER)
	await _seconds(0.1)
	_check("Enter puts it on", world.hud().menu_items[at].contains("‹ B 1234 WQF ›"), world.hud().menu_items[at])
	await _tap(KEY_ENTER)
	await _type("z")
	await _tap(KEY_ESCAPE)
	await _seconds(0.1)
	v = world.hud()
	_check("Esc keeps the old one and the garage", v.mode == "garage" and v.menu_items[at].contains("‹ B 1234 WQF ›"), v.menu_items[at])
	while world.hud().menu_selected != row:
		await _tap(KEY_UP)


func _type(letter: String) -> void:
	for down in [true, false]:
		var event := _key(OS.find_keycode_from_string("Space" if letter == " " else letter.to_upper()), down)
		event.unicode = letter.unicode_at(0)
		Input.parse_input_event(event)
		await get_tree().process_frame


func _own_horn() -> void:
	for ending: String in ["mp3", "ogg", "wav"]:
		if FileAccess.file_exists("user://klakson." + ending):
			print("skip  there is a horn of the player already")
			return
	var row := func() -> String: return world.hud().menu_items[-4]
	for i in 4:
		await _tap(KEY_UP)
	await _tap(KEY_LEFT)
	await _seconds(0.2)
	_check("the horn of the player waits for a file", row.call().contains("belum ada file"), row.call())
	FileAccess.open("user://klakson.mp3", FileAccess.WRITE).store_string("not a sound")
	await _seconds(1.5)
	_check("a broken file is named as such", row.call().contains("tidak terbaca"), row.call())
	DirAccess.remove_absolute("user://klakson.mp3")
	var sound := ProjectSettings.globalize_path("res://").path_join("../crates/game/assets/telolet.wav")
	DirAccess.copy_absolute(sound, "user://klakson.wav")
	await _seconds(1.5)
	_check("a good one is read while the game runs", row.call().contains("(14 detik)"), row.call())
	DirAccess.remove_absolute("user://klakson.wav")
	await _tap(KEY_RIGHT)
	_check("and the plain horn comes after it", row.call().contains("Standar"), row.call())
	for i in 4:
		await _tap(KEY_DOWN)


func _put_back(path: String, text: String) -> void:
	if text == "":
		DirAccess.remove_absolute(path)
	else:
		FileAccess.open(path, FileAccess.WRITE).store_string(text)


func _check(what: String, good: bool, value: Variant = null) -> void:
	print("%s  %s" % ["ok  " if good else "FAIL", what])
	if not good:
		_failures += 1
		print("      ", value if value != null else world.hud())


func _hold(code: Key, seconds: float) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.physical_keycode = code
		event.keycode = code
		event.pressed = pressed
		Input.parse_input_event(event)
		if pressed:
			await _seconds(seconds)
	await get_tree().process_frame


func _tap(code: Key) -> void:
	await _hold(code, 0.05)
	await _seconds(0.05)


func _press(button: JoyButton) -> void:
	for pressed in [true, false]:
		var event := InputEventJoypadButton.new()
		event.button_index = button
		event.pressed = pressed
		event.pressure = 1.0 if pressed else 0.0
		Input.parse_input_event(event)
		await _seconds(0.05)
	await _seconds(0.05)


func _stick(axis: JoyAxis, value: float, seconds: float) -> void:
	for v in [value, 0.0]:
		var event := InputEventJoypadMotion.new()
		event.axis = axis
		event.axis_value = v
		Input.parse_input_event(event)
		if v != 0.0:
			await _seconds(seconds)
	await get_tree().process_frame


func _seconds(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, true).timeout


func _camera() -> Camera3D:
	return get_viewport().get_camera_3d()


func _key(code: Key, pressed: bool) -> InputEventKey:
	var event := InputEventKey.new()
	event.physical_keycode = code
	event.keycode = code
	event.pressed = pressed
	return event
