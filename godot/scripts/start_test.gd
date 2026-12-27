extends Node
## Starts from the first screen, goes back to it, starts elsewhere, goes on with
## that journey another time, and quits, all with keys. The driving world is made anew each time.
## godot --headless --path godot --fixed-fps 60 res://scenes/start_test.tscn
## Needs data/build/sitinjau and data/build/bakauheni.

const LAST := "user://start.txt"
const JOURNEY := "user://journey.toml"

var _failures := 0
## Text of the files of the player.
var _own := {}
var _over := false


func _ready() -> void:
	# The choice and the journey of the player come back at the end.
	for file: String in [LAST, JOURNEY]:
		_own[file] = FileAccess.get_file_as_string(file) if FileAccess.file_exists(file) else ""
	DirAccess.remove_absolute(JOURNEY)
	# Scenes come and go, and this stays.
	reparent.call_deferred(get_tree().root)
	await get_tree().process_frame
	await get_tree().process_frame
	get_tree().current_scene = null
	get_tree().change_scene_to_file("res://scenes/start.tscn")
	await _seconds(0.5)
	StartChoice.choose("sitinjau", "")
	get_tree().reload_current_scene()
	await _seconds(0.5)
	_check("the last place is ready to go", _focus() == StartChoice.words("Kaki tanjakan"), _focus())
	await _tap(KEY_ENTER)
	await _drives("Sitinjau")
	await _seconds(2.0)
	_check("the city has its name on the screen", _world().hud().get("area") == "PADANG", _world().hud().get("area"))

	await _choose("Menu awal")
	await _seconds(1.0)
	_check("a look around is no journey to keep", not FileAccess.file_exists(JOURNEY))
	_check("the first screen is back", get_tree().current_scene.name == "Start", get_tree().current_scene.name)
	_check("with the mouse", Input.mouse_mode == Input.MOUSE_MODE_VISIBLE)

	# To the list of maps, one up from the last, and to its second place.
	await _tap(KEY_LEFT)
	for i in 6:
		await _tap(KEY_DOWN)
	while get_viewport().gui_get_focus_owner() and not _focus().begins_with("Bakauheni"):
		await _tap(KEY_UP)
	await _tap(KEY_ENTER)
	await _tap(KEY_DOWN)
	_check("another map shows its places", _focus() == "Bandar Lampung", _focus())
	await _tap(KEY_ENTER)
	await _drives("Bakauheni")
	var place: Vector2 = Vector2(_world().hud().latitude, _world().hud().longitude)
	_check("in the city that was chosen", place.distance_to(Vector2(-5.4290, 105.2620)) < 0.03, place)

	await _seconds(2.0)
	_check("and so has this one", _world().hud().get("area") == "BANDAR LAMPUNG", _world().hud().get("area"))

	await _journey()

	if _failures:
		print("%d FAILED" % _failures)
		_over = true
		get_tree().quit(1)
		return
	print("Leaves the game now.")
	_over = true
	await _choose("Keluar dari game")
	await _seconds(3.0)
	print("FAIL  the game is still there")
	get_tree().quit(1)


## Leaving the game writes the journey once more, so this comes after that.
func _exit_tree() -> void:
	if not _over:
		return
	for file: String in _own:
		if _own[file]:
			FileAccess.open(file, FileAccess.WRITE).store_string(_own[file])
		else:
			DirAccess.remove_absolute(file)


## Goes far enough for a journey, ends the game, and goes on with it.
func _journey() -> void:
	await _choose("Perjalanan cepat")
	await _tap(KEY_F)
	await _loaded(func() -> bool: return _world().has_begun())
	await _tap(KEY_V)
	await _choose("Istirahat dua jam")
	await _seconds(0.5)
	await _tap(KEY_F)
	await _seconds(6.0)
	_check("a rest saves the journey", FileAccess.file_exists(JOURNEY))
	DirAccess.remove_absolute(JOURNEY)
	get_tree().root.propagate_notification(NOTIFICATION_WM_CLOSE_REQUEST)
	_check("closing the window too", FileAccess.file_exists(JOURNEY))
	DirAccess.remove_absolute(JOURNEY)
	var before: Dictionary = _world().hud()
	await _choose("Menu awal")
	await _seconds(1.0)
	_check("and so does the way to the first screen", FileAccess.file_exists(JOURNEY))
	print("      ", FileAccess.get_file_as_string(JOURNEY).replace("\n", "  "))

	_check("where it is the first choice", _focus() == StartChoice.words("Lanjutkan perjalanan"), _focus())
	await _tap(KEY_ENTER)
	await _loaded(func() -> bool: return _world().has_begun())
	var now: Dictionary = _world().hud()
	_check("it goes on without a question", now.menu_items.is_empty(), now.menu_items)
	var far := Vector2(now.latitude - before.latitude, now.longitude - before.longitude) * 111_000.0
	_check("where the car stood", far.length() < 40.0, far)
	_check("on the road at that height", absf(now.altitude - before.altitude) < 2.0, [before.altitude, now.altitude])
	_check("pointing the same way", absf(angle_difference(now.map_car_yaw, before.map_car_yaw)) < 0.6, [before.map_car_yaw, now.map_car_yaw])
	_check("with the same tank", absf(now.fuel_l - before.fuel_l) < 0.2, [before.fuel_l, now.fuel_l])
	_check("on the same day at the same hour", now.day == before.day and absf(now.hour - before.hour) < 0.1, [before.hour, now.hour])
	_check("in the same weather", now.weather == before.weather, [before.weather, now.weather])
	await _seconds(1.0)


func _loaded(ready: Callable) -> void:
	await _seconds(0.5)
	for i in 3600:
		if _world() and ready.call():
			return
		await get_tree().process_frame


## Waits for the world, starts at once and drives a few metres.
func _drives(where: String) -> void:
	for i in 3600:
		if _world() and _world().hud().menu_items.size() > 0:
			break
		await get_tree().process_frame
	_check("%s is loaded" % where, _world() and _world().region_name().contains(where), _world().region_name() if _world() else "")
	await _tap(KEY_F)
	_check("and the drive begins", _world().has_begun())
	await _seconds(1.0)


## Opens the menu of the car and takes a row from the end of it.
func _choose(row: String) -> void:
	await _tap(KEY_F)
	var items: PackedStringArray = _world().hud().menu_items
	var at := items.find(StartChoice.words(row))
	_check("the menu of the car has: %s" % row, at >= 0, items)
	for i in items.size() - at:
		await _tap(KEY_UP)
	await _tap(KEY_F)


func _world() -> DriveWorld:
	var scene := get_tree().current_scene
	return scene.get_node_or_null("World") if scene else null


func _focus() -> String:
	var owner := get_viewport().gui_get_focus_owner() as Button
	return owner.text if owner else ""


func _check(what: String, good: bool, value: Variant = null) -> void:
	print("%s  %s" % ["ok  " if good else "FAIL", what])
	if not good:
		_failures += 1
		print("      ", value)


func _tap(code: Key) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.physical_keycode = code
		event.keycode = code
		event.pressed = pressed
		Input.parse_input_event(event)
		await _seconds(0.05)
	await _seconds(0.05)


func _seconds(seconds: float) -> void:
	await get_tree().create_timer(seconds, true, true).timeout
