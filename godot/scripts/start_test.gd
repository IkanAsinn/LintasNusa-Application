extends Node
## Starts from the first screen, goes back to it, starts elsewhere, and quits,
## all with keys. The driving world is made anew each time.
## godot --headless --path godot --fixed-fps 60 res://scenes/start_test.tscn
## Needs data/build/sitinjau and data/build/bakauheni.

const LAST := "user://start.txt"

var _failures := 0


func _ready() -> void:
	# The choice of the player comes back at the end.
	var last := FileAccess.get_file_as_string(LAST) if FileAccess.file_exists(LAST) else ""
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

	await _choose("Menu awal")
	await _seconds(1.0)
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

	if last:
		FileAccess.open(LAST, FileAccess.WRITE).store_string(last)
	else:
		DirAccess.remove_absolute(LAST)
	if _failures:
		print("%d FAILED" % _failures)
		get_tree().quit(1)
		return
	print("Leaves the game now.")
	await _choose("Keluar dari game")
	await _seconds(3.0)
	print("FAIL  the game is still there")
	get_tree().quit(1)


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
