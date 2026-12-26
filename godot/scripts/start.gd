extends Control
## The first screen: which map, and where on it the drive begins.

const Kit := preload("res://scripts/ui_kit.gd")
const BATIK := preload("res://shaders/batik.gdshader")
const LAYERS := preload("res://shaders/loading_picture.gdshader")
const PICTURE := "res://assets/loading/%s_%s.webp"
const SCENES: Array[String] = ["morning", "sunset", "bus", "fields", "dusk"]
const DRIVE := "res://scenes/drive.tscn"
const PLACES := "res://data/places.json"
const DRIFT_SECONDS := 40.0

var _maps: Array
var _chosen := 0
var _time := 0.0
var _picture := ColorRect.new()
var _map_list := VBoxContainer.new()
var _place_list := VBoxContainer.new()
var _about := Kit.label("", 20, Kit.SOFT)
var _foot := HBoxContainer.new()
## The saved journey, empty without one.
var _journey := {}
var _continue: Button


func _ready() -> void:
	# Tests and shortcuts say themselves what they want. --first-screen shows it
	# all the same, and --pick=MAP also starts at the first place of that map.
	var arguments := OS.get_cmdline_user_args()
	var pick := ""
	for argument in arguments:
		if argument.begins_with("--pick="):
			pick = argument.trim_prefix("--pick=")
	if not arguments.is_empty() and not arguments.has("--first-screen") and not pick:
		visible = false
		get_tree().change_scene_to_file.call_deferred(DRIVE)
		return
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	StartChoice.load_language()
	_journey = StartChoice.journey()
	_maps = JSON.parse_string(FileAccess.get_file_as_string(PLACES))
	var last := StartChoice.last()
	for i in _maps.size():
		_maps[i].installed = StartChoice.is_installed(_maps[i].map)
	_chosen = maxi(_maps.find_custom(func(m: Dictionary) -> bool: return m.installed), 0)
	if last.size() > 0:
		var again := _maps.find_custom(func(m: Dictionary) -> bool: return m.map == last[0] and m.installed)
		_chosen = again if again >= 0 else _chosen
	_build()
	_fill(last[1] if last.size() > 1 else "")
	if _continue:
		_continue.grab_focus()
	if pick:
		_pick.call_deferred(pick)


func _process(delta: float) -> void:
	_time += delta
	if _picture.material:
		_picture.material.set_shader_parameter("moment", sin(_time / DRIFT_SECONDS * TAU))
		_picture.material.set_shader_parameter("shape", size.x / maxf(size.y, 1.0))


func _build() -> void:
	var scene: String = SCENES.pick_random()
	_picture.material = ShaderMaterial.new()
	_picture.material.shader = LAYERS
	_picture.material.set_shader_parameter("scene", load(PICTURE % [scene, "scene"]))
	_picture.material.set_shader_parameter("car", load(PICTURE % [scene, "car"]))
	_picture.material.set_shader_parameter("drift", 0.02)
	_picture.material.set_shader_parameter("opacity", 1.0)
	_picture.set_anchors_preset(PRESET_FULL_RECT)
	add_child(_picture)
	var shade := ColorRect.new()
	shade.color = Color(Kit.INK, 0.35)
	shade.set_anchors_preset(PRESET_FULL_RECT)
	add_child(shade)

	var page := VBoxContainer.new()
	page.set_anchors_and_offsets_preset(PRESET_FULL_RECT, PRESET_MODE_MINSIZE, 72)
	page.add_theme_constant_override("separation", 26)
	add_child(page)
	page.add_child(Kit.label("LINTAS NUSA", 68, Kit.CREAM, Kit.bold(0.14)))
	page.add_child(Kit.label(StartChoice.words("Jawa dan Sumatera, satu banding satu"), 24, Kit.GOLD, Kit.bold()))

	if _journey:
		page.add_child(_continue_button())
	var cards := HBoxContainer.new()
	cards.add_theme_constant_override("separation", 32)
	page.add_child(cards)
	cards.add_child(_card(StartChoice.words("Peta"), _map_list, 620.0))
	cards.add_child(_card(StartChoice.words("Mulai dari"), _place_list, 620.0))
	_about.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	var note := MarginContainer.new()
	for side in ["left", "right", "top"]:
		note.add_theme_constant_override("margin_" + side, 28 if side != "top" else 14)
	note.add_theme_constant_override("margin_bottom", 12)
	note.add_child(_about)
	_map_list.get_parent().add_child(note)
	var gap := Control.new()
	gap.size_flags_vertical = SIZE_EXPAND_FILL
	page.add_child(gap)
	_foot.add_theme_constant_override("separation", 18)
	page.add_child(_foot)
	_foot.add_child(_button(StartChoice.words("Language: English"), _switch_language, 300.0))
	_foot.add_child(_button(StartChoice.words("Keluar dari game"), get_tree().quit, 300.0))


func _card(title: String, list: VBoxContainer, wide: float) -> PanelContainer:
	var card := PanelContainer.new()
	var box := Kit.card(Kit.GOLD, SIDE_BOTTOM, 0.0)
	box.content_margin_left = 0.0
	box.content_margin_bottom = 12.0
	card.add_theme_stylebox_override("panel", box)
	card.custom_minimum_size.x = wide
	card.size_flags_vertical = SIZE_SHRINK_BEGIN
	var rows := VBoxContainer.new()
	card.add_child(rows)
	var header := ColorRect.new()
	header.custom_minimum_size.y = 62.0
	var batik := ShaderMaterial.new()
	batik.shader = BATIK
	batik.set_shader_parameter("slant", 0.35)
	header.material = batik
	header.resized.connect(func() -> void: batik.set_shader_parameter("size", header.size))
	var words := Kit.label(title, 30, Kit.CREAM, Kit.bold())
	words.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	words.offset_left = 28.0
	words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	header.add_child(words)
	rows.add_child(header)
	list.add_theme_constant_override("separation", 2)
	rows.add_child(list)
	return card


func _button(text: String, does: Callable, wide := 0.0) -> Button:
	var made := Button.new()
	made.text = text
	made.alignment = HORIZONTAL_ALIGNMENT_LEFT
	made.custom_minimum_size = Vector2(wide, 52.0)
	made.add_theme_font_size_override("font_size", 23)
	made.add_theme_font_override("font", Kit.bold())
	var plain := _box(Color(Kit.CARD, 0.0 if wide == 0.0 else 0.9))
	var over := _box(Kit.LIFTED)
	var lit := _box(Kit.GOLD)
	for state in ["normal", "disabled"]:
		made.add_theme_stylebox_override(state, plain)
	made.add_theme_stylebox_override("hover", over)
	made.add_theme_stylebox_override("pressed", lit)
	# Godot draws the focus over the text, so the box behind it changes instead.
	made.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	made.focus_entered.connect(func() -> void:
		for state in ["normal", "hover"]:
			made.add_theme_stylebox_override(state, lit))
	made.focus_exited.connect(func() -> void:
		made.add_theme_stylebox_override("normal", plain)
		made.add_theme_stylebox_override("hover", over))
	for state in ["font_color", "font_hover_color"]:
		made.add_theme_color_override(state, Kit.CREAM)
	for state in ["font_focus_color", "font_pressed_color", "font_hover_pressed_color"]:
		made.add_theme_color_override(state, Kit.INK)
	made.add_theme_color_override("font_disabled_color", Color(Kit.SOFT, 0.55))
	made.pressed.connect(does)
	return made


func _continue_button() -> Button:
	_continue = _button(StartChoice.words("Lanjutkan perjalanan"), _go_on, 1272.0)
	_continue.custom_minimum_size.y = 92.0
	# As wide as the two cards below it.
	_continue.size_flags_horizontal = SIZE_SHRINK_BEGIN
	for state in ["normal", "hover", "pressed", "disabled"]:
		_continue.get_theme_stylebox(state).content_margin_bottom = 36.0
	var where: String = _journey.map
	for map: Dictionary in _maps:
		if map.map == _journey.map:
			where = StartChoice.words(map.name)
	var road: String = ", " + _journey.road if _journey.road else ""
	var words := StartChoice.words("{0}{1}  ·  hari ke-{2}, {3}  ·  {4}, {5} L di tangki")
	var detail := Kit.label(words.format([where, road, _journey.day, _journey.clock, _journey.vehicle, _journey.litres]), 19, Kit.SOFT)
	detail.set_anchors_and_offsets_preset(PRESET_BOTTOM_WIDE)
	detail.offset_left = 28.0
	detail.offset_right = -28.0
	detail.offset_top = -44.0
	detail.offset_bottom = -12.0
	detail.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_continue.add_child(detail)
	_continue.focus_entered.connect(func() -> void: detail.add_theme_color_override("font_color", Kit.INK))
	_continue.focus_exited.connect(func() -> void: detail.add_theme_color_override("font_color", Kit.SOFT))
	return _continue


func _go_on() -> void:
	StartChoice.resume()
	get_tree().change_scene_to_file(DRIVE)


func _box(color: Color) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = color
	box.set_corner_radius_all(4)
	box.content_margin_left = 28.0
	box.content_margin_right = 28.0
	return box


## Lists the maps, and the places of the chosen one with `place` ready to go.
func _fill(place := "") -> void:
	Kit.clear(_map_list)
	for i in _maps.size():
		var map: Dictionary = _maps[i]
		var title: String = map.name
		if not map.installed:
			title += "  ·  " + StartChoice.words("belum terpasang")
		var button := _button(title, _choose_map.bind(i))
		button.disabled = not map.installed
		button.focus_mode = FOCUS_ALL if map.installed else FOCUS_NONE
		if i == _chosen and map.installed:
			button.add_theme_color_override("font_color", Kit.GOLD)
		_map_list.add_child(button)
	Kit.clear(_place_list)
	var chosen: Dictionary = _maps[_chosen]
	if not chosen.installed:
		_about.text = StartChoice.words("Belum ada peta. Jalankan installer lagi, lalu pilih petanya.")
		_foot.get_child(0).grab_focus()
		return
	_about.text = StartChoice.words(chosen.about)
	if _maps.any(func(m: Dictionary) -> bool: return not m.installed):
		_about.text += "\n" + StartChoice.words("Peta lain bisa ditambah dengan menjalankan installer lagi.")
	if _journey:
		_about.text += "\n" + StartChoice.words("Perjalanan baru menggantikan yang tersimpan setelah berjalan 500 m.")
	var ready_place: Button
	for entry: Array in chosen.places:
		var button := _button(StartChoice.words(entry[0]), _go.bind(chosen.map, entry[1]))
		_place_list.add_child(button)
		if ready_place == null or entry[1] == place:
			ready_place = button
	ready_place.grab_focus()


func _choose_map(index: int) -> void:
	_chosen = index
	_fill()


func _go(map: String, place: String) -> void:
	StartChoice.choose(map, place)
	get_tree().change_scene_to_file(DRIVE)


func _switch_language() -> void:
	StartChoice.switch_language()
	get_tree().reload_current_scene()


func _pick(map: String) -> void:
	var index := _maps.find_custom(func(m: Dictionary) -> bool: return m.map == map)
	if index < 0 or not _maps[index].installed:
		printerr("the map %s is not installed" % map)
		get_tree().quit(1)
		return
	_choose_map(index)
	get_viewport().gui_get_focus_owner().pressed.emit()
