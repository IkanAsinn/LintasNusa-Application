extends Node
## Presses real keys in the real scene and checks what the car does.
## godot --headless --path godot --fixed-fps 60 res://scenes/input_test.tscn

@onready var world: DriveWorld = $Drive/World

var _failures := 0


func _ready() -> void:
	world.use_language("id")
	while not world.has_begun():
		await get_tree().process_frame
	await _seconds(1.0)
	await _hold(KEY_F, 0.1)
	await _seconds(2.0)
	_check("parked until the first input", world.hud().speed_kmh < 0.1)

	var start: float = world.hud().latitude
	await _hold(KEY_W, 5.0)
	_check("W drives forward, north from the start", world.hud().speed_kmh > 30.0 and world.hud().latitude > start)
	await _hold(KEY_S, 5.0)
	_check("S stops the car and keeps it stopped", world.hud().speed_kmh < 0.1)

	Input.parse_input_event(_key(KEY_S, true))
	await _hold(KEY_Q, 0.1)
	await _seconds(0.5)
	_check("Q selects reverse at a standstill", world.hud().gear == "R")
	Input.parse_input_event(_key(KEY_S, false))
	var before: float = world.hud().latitude
	await _hold(KEY_W, 2.0)
	_check("W then drives backwards", world.hud().latitude < before)
	await _hold(KEY_S, 3.0)
	await _hold(KEY_E, 0.1)
	await _seconds(0.5)
	_check("E selects drive again", world.hud().gear == "D1")

	await _hold(KEY_M, 0.1)
	_check("M switches to manual", world.hud().gear == "M1")
	Input.parse_input_event(_key(KEY_W, true))
	await _seconds(3.0)
	await _hold(KEY_E, 0.1)
	await _seconds(0.6)
	Input.parse_input_event(_key(KEY_W, false))
	_check("E shifts up in manual", world.hud().gear == "M2")
	await _hold(KEY_M, 0.1)

	# Driving straight on has ended against a house or a tree by now.
	await _hold(KEY_R, 0.1)
	Input.parse_input_event(_key(KEY_W, true))
	await _seconds(2.0)
	var west: float = world.hud().longitude
	await _hold(KEY_A, 1.0)
	Input.parse_input_event(_key(KEY_W, false))
	# Not for long: there are houses and poles beside the road.
	_check("A steers left, west from here", world.hud().longitude < west - 0.00001)

	var camera := get_viewport().get_camera_3d()
	var fov := camera.fov
	await _hold(KEY_C, 0.1)
	_check("C changes the camera", not is_equal_approx(camera.fov, fov))

	await _hold(KEY_R, 0.1)
	await _seconds(1.0)
	_check("R leaves the car at rest", world.hud().speed_kmh < 0.1)

	# The same with a controller, as far as events can stand in for a real one.
	_axis(JOY_AXIS_TRIGGER_RIGHT, 1.0)
	await _seconds(4.0)
	_axis(JOY_AXIS_TRIGGER_RIGHT, 0.0)
	var fast: float = world.hud().speed_kmh
	_check("the right trigger drives", fast > 15.0)
	_check("the help names controller buttons", world.help_text().contains("RT, LT") or world.help_text().contains("R2, L2"))
	_axis(JOY_AXIS_TRIGGER_LEFT, 1.0)
	await _seconds(1.5)
	_axis(JOY_AXIS_TRIGGER_LEFT, 0.0)
	_check("the left trigger brakes", world.hud().speed_kmh < fast - 10.0)
	var lights: String = world.hud().lights
	await _press(JOY_BUTTON_B)
	_check("B or circle changes the lights", world.hud().lights != lights)
	fov = camera.fov
	await _press(JOY_BUTTON_Y)
	await _seconds(0.1)
	_check("Y or triangle changes the camera", not is_equal_approx(camera.fov, fov))
	await _press(JOY_BUTTON_BACK)
	await _seconds(1.0)
	_check("View or Create leads back to the road", world.hud().speed_kmh < 0.1)
	print("input test: %s" % ("passed" if _failures == 0 else "%d failed" % _failures))
	get_tree().quit(1 if _failures else 0)


func _check(what: String, good: bool) -> void:
	print("%s  %s" % ["ok  " if good else "FAIL", what])
	if not good:
		_failures += 1
		print("      ", world.hud())


func _key(code: Key, pressed: bool) -> InputEventKey:
	var event := InputEventKey.new()
	event.physical_keycode = code
	event.pressed = pressed
	return event


func _axis(axis: JoyAxis, value: float) -> void:
	var event := InputEventJoypadMotion.new()
	event.axis = axis
	event.axis_value = value
	Input.parse_input_event(event)


func _press(button: JoyButton) -> void:
	for pressed in [true, false]:
		var event := InputEventJoypadButton.new()
		event.button_index = button
		event.pressed = pressed
		Input.parse_input_event(event)
		await _seconds(0.1)


func _hold(code: Key, seconds: float) -> void:
	Input.parse_input_event(_key(code, true))
	await _seconds(seconds)
	Input.parse_input_event(_key(code, false))
	await get_tree().process_frame


func _seconds(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, true).timeout
