extends Node
## Gets out of the car, walks, uses the places of a filling station and sleeps,
## with the events of a keyboard and of a controller.
## godot --headless --path godot --fixed-fps 60 res://scenes/walk_test.tscn -- --hour=12.5 --park=FuelStation:-3:7.7

@onready var world: DriveWorld = $Drive/World

var _failures := 0


func _ready() -> void:
	world.use_language("id")
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	_check("the game asks whether to change the car first", world.hud().menu_items.size() == 3)
	await _tap(KEY_F)
	await _seconds(1.0)
	var v := world.hud()
	_check("the drive starts in the car", v.mode == "car" and v.menu_title == "")
	var fuel: float = v.fuel_l

	await _tap(KEY_F)
	_check("F opens the menu of the car", world.hud().menu_title.contains("real life"), world.hud().menu_title)
	await _tap(KEY_ESCAPE)
	_check("Esc closes it", world.hud().menu_title == "")
	await _press(JOY_BUTTON_DPAD_UP)
	_check("so does D-pad up on a controller", world.hud().menu_title != "")
	await _press(JOY_BUTTON_A)
	await _seconds(0.6)
	v = world.hud()
	_check("the first entry gets out", v.mode == "foot")
	_check("standing on the ground", v.altitude - world.floor_height() > -0.02 and v.altitude - world.floor_height() < 0.35, v.altitude - world.floor_height())
	_check("the help names controller buttons", world.help_text().contains("Stik kiri"))

	var from: Vector3 = _camera().position
	await _stick(JOY_AXIS_LEFT_Y, -1.0, 1.0)
	var walked: float = _flat(_camera().position - from)
	_check("the left stick walks at walking pace", walked > 1.0 and walked < 2.2, walked)
	var turned: float = _camera().rotation.y
	await _stick(JOY_AXIS_RIGHT_X, 1.0, 0.5)
	_check("the right stick turns the head", absf(angle_difference(turned, _camera().rotation.y)) > 0.8)
	from = _camera().position
	await _hold(KEY_W, 1.0)
	_check("W walks too", _flat(_camera().position - from) > 0.8)

	# To the pump. The test helper only turns and places the walker.
	world.stand_at("FuelStation", -3.0, 6.42)
	await _seconds(0.4)
	_check("the pump offers itself", world.hud().prompt.contains("Pompa solar"), world.hud().prompt)
	await _tap(KEY_F)
	_check("and has a menu", world.hud().menu_title == "Pompa solar", world.hud().message)
	await _tap(KEY_DOWN)
	await _tap(KEY_F)
	await _seconds(11.0)
	var added: float = world.hud().fuel_l - fuel
	_check("20 litres go in", absf(added - 20.0) < 0.1, added)
	world.stand_at("FuelStation", 3.0, 6.9)
	await _seconds(0.3)
	await _tap(KEY_F)
	_check("petrol is refused", world.hud().message.contains("solar"), world.hud().message)

	world.stand_at("Restroom", -3.0, -1.0)
	await _seconds(0.3)
	_check("one can stand inside the toilet", world.hud().prompt.contains("toilet"), world.hud().prompt)
	var hour: float = world.hud().hour
	await _tap(KEY_F)
	await _seconds(2.0)
	_check("nothing is shown meanwhile", world.hud().dark > 0.99)
	await _seconds(2.5)
	_check("five minutes pass", world.hud().mode == "foot" and world.hud().hour - hour > 4.5 / 60.0)

	world.stand_at("PrayerRoom", 0.0, -0.2)
	await _seconds(0.4)
	await _tap(KEY_F)
	_check("prayer needs wudu first", world.hud().mode == "foot" and world.hud().message.contains("wudu"), world.hud().message)
	world.stand_at("PrayerRoom", 4.2, -0.5)
	await _seconds(0.3)
	await _tap(KEY_F)
	await _seconds(6.5)
	world.stand_at("PrayerRoom", 0.0, -0.2)
	await _seconds(0.4)
	await _tap(KEY_F)
	await _seconds(1.0)
	_check("then it is time for Dzuhur", world.hud().caption == "Sholat Dzuhur", world.hud().message)
	await _seconds(11.5)
	_check("which ends by itself", world.hud().message.contains("selesai"), world.hud().message)

	# Walls hold: walking at the back wall of the toilets must not get through.
	world.stand_at("Restroom", 0.0, 1.4)
	await _seconds(0.2)
	from = _camera().position
	world.face_back("Restroom")
	await _hold(KEY_W, 2.0)
	_check("walls are solid", _flat(_camera().position - from) < 1.2, _flat(_camera().position - from))

	await _tap(KEY_R)
	await _seconds(0.4)
	_check("R leads back to the car", world.hud().prompt.contains("Masuk mobil"), world.hud().prompt)
	await _press(JOY_BUTTON_A)
	await _seconds(0.5)
	_check("and in again", world.hud().mode == "car")
	_check("the car did not move", world.hud().speed_kmh < 0.1)

	var day: int = world.hud().day
	await _tap(KEY_F)
	await _tap(KEY_DOWN)
	await _tap(KEY_F)
	await _seconds(8.0)
	_check("sleep shows the land from above", world.hud().mode == "film" and _camera().position.y > world.floor_height() + 30.0)
	await _seconds(16.0)
	v = world.hud()
	_check("morning comes at half past five", v.mode == "car" and absf(v.hour - 5.5) < 0.1, v.hour)
	_check("of the next day", v.day == day + 1, v.day)

	# Not longer: what grows behind the station changes with the map.
	await _hold(KEY_W, 2.0)
	_check("and the car drives again", world.hud().speed_kmh > 15.0, world.hud().speed_kmh)
	print("walk test: %s" % ("passed" if _failures == 0 else "%d failed" % _failures))
	get_tree().quit(1 if _failures else 0)


func _camera() -> Camera3D:
	return get_viewport().get_camera_3d()


func _flat(d: Vector3) -> float:
	return Vector2(d.x, d.z).length()


func _check(what: String, good: bool, value: Variant = null) -> void:
	print("%s  %s" % ["ok  " if good else "FAIL", what])
	if not good:
		_failures += 1
		print("      ", value if value != null else world.hud())


func _hold(code: Key, seconds: float) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.physical_keycode = code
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
