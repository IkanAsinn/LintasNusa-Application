extends CanvasLayer
## Pictures from the game, the name of the area, facts and tips, until the
## ground around the car is ready.

const Kit := preload("res://scripts/ui_kit.gd")
const BATIK := preload("res://shaders/batik.gdshader")
const LAYERS := preload("res://shaders/loading_picture.gdshader")
const FOLDER := "res://assets/loading/%s_%s.webp"
## Scene, vehicle in it, and how far that drifts the way it faces, in screen
## widths.
const PICTURES: Array[Array] = [
	["station", "raizan", -0.022],
	["morning", "raizan", 0.022],
	["village", "raizan", -0.022],
	["bus", "tenryu_liner", 0.018],
	["sunset", "ryujin_1000rr", 0.022],
	["commute", "suzume_125", -0.022],
	["fields", "yamaneko_trail", -0.022],
	["rain", "hakobi", -0.022],
	["dusk", "ryusei_gt", 0.022],
]
const SHORTEST := 5.0
const FACT_SECONDS := 5.0
const PICTURE_SECONDS := 5.5
const BLEND_SECONDS := 0.9
const FADE_SECONDS := 0.8

@onready var world: DriveWorld = $"../World"
@onready var screen: Control = $Screen
@onready var old: ColorRect = $Screen/Old
@onready var picture: ColorRect = $Screen/Picture
@onready var card: PanelContainer = $Screen/Card
@onready var bar: Control = $Screen/Bar

var _time := 0.0
var _picture_time := 0.0
var _old_time := 0.0
var _order: Array[int] = []
var _index := 0
var _leaving := false
var _lines := PackedStringArray()
var _line := -1
var _vehicle := Kit.label("", 30, Kit.CREAM, Kit.bold(0.14))
var _real_life := Kit.label("", 18, Kit.GOLD, Kit.bold())
var _fact := Kit.label("", 25, Kit.CREAM)


func _ready() -> void:
	# In another order every time.
	_order.assign(range(PICTURES.size()))
	if not world.is_unattended():
		_order.shuffle()
	for view: ColorRect in [old, picture]:
		view.material = ShaderMaterial.new()
		view.material.shader = LAYERS
	_show_picture(picture, _index)
	old.visible = false
	var name_label := Kit.label("LINTAS NUSA", 58, Kit.CREAM, Kit.bold(0.14))
	var motto := Kit.label(world.words("Jawa dan Sumatera, satu banding satu"), 22, Kit.GOLD, Kit.bold())
	for words: Label in [name_label, motto]:
		# Readable on a white wall too.
		words.add_theme_color_override("font_outline_color", Color(Kit.INK, 0.75))
		words.add_theme_constant_override("outline_size", 8)
		$Screen/Title.add_child(words)
	for words: Label in [_vehicle, _real_life]:
		words.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		words.add_theme_color_override("font_outline_color", Color(Kit.INK, 0.75))
		words.add_theme_constant_override("outline_size", 7)
		$Screen/Vehicle.add_child(words)

	var box := Kit.card(Kit.GOLD, SIDE_BOTTOM, 0.0)
	box.content_margin_left = 0.0
	box.content_margin_bottom = 5.0
	card.add_theme_stylebox_override("panel", box)
	var error := world.error_message()
	_add_header("Lintas Nusa" if error else world.region_name())
	if not error:
		_add_sources(world.attribution())
	var inside := MarginContainer.new()
	for side in ["left", "right"]:
		inside.add_theme_constant_override("margin_" + side, 28)
	for side in ["top", "bottom"]:
		inside.add_theme_constant_override("margin_" + side, 18)
	_fact.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_fact.custom_minimum_size.y = 76.0
	_fact.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	inside.add_child(_fact)
	$Screen/Card/Rows.add_child(inside)
	if error:
		_fact.text = error
		bar.visible = false
		$Screen/Shade.texture = null
		picture.visible = false
		set_process(false)
		return
	_lines = _facts_and_tips()


## Who made the data of the map. The licences ask for the whole text, so it has
## the width of the screen below the bar.
func _add_sources(text: String) -> void:
	var words := Kit.label(text, 14, Color(Kit.CREAM, 0.8))
	words.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	words.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	words.offset_left = 80.0
	words.offset_right = -80.0
	words.offset_top = -56.0
	words.offset_bottom = -6.0
	screen.add_child(words)


func _add_header(title: String) -> void:
	var header := ColorRect.new()
	header.custom_minimum_size.y = 72.0
	var batik := ShaderMaterial.new()
	batik.shader = BATIK
	batik.set_shader_parameter("slant", 0.35)
	header.material = batik
	header.resized.connect(func() -> void: batik.set_shader_parameter("size", header.size))
	var words := VBoxContainer.new()
	words.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	words.offset_left = 28.0
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	words.add_child(Kit.label(title, 40, Kit.CREAM, Kit.bold()))
	header.add_child(words)
	$Screen/Card/Rows.add_child(header)


## Facts about the area and tips take turns.
func _facts_and_tips() -> PackedStringArray:
	var tips := [
		world.words("Mobil bisa dikustom sebelum jalan. Norak boleh, malah dianjurkan."),
		world.words("Mengantuk? Berhenti, lalu tidur di mobil sampai pagi."),
		world.words("Isi bahan bakar sesuai mobilnya: solar atau bensin 92."),
		world.words("Pemandangan bagus? Buka mode foto dan waktu akan berhenti."),
	]
	var facts := world.facts()
	var lines := PackedStringArray()
	for i in maxi(facts.size(), tips.size()):
		if i < facts.size():
			lines.append(facts[i])
		if i < tips.size():
			lines.append(tips[i])
	return lines


func _process(delta: float) -> void:
	_time += delta
	_picture_time += delta
	_old_time += delta
	_drift(picture, _picture_time)
	_drift(old, _old_time)
	var shown := smoothstep(0.0, BLEND_SECONDS, _picture_time) if old.visible else 1.0
	picture.material.set_shader_parameter("opacity", shown)
	if _picture_time > PICTURE_SECONDS:
		_next_picture()
	if _leaving:
		return
	_show_line()
	var ready_share := world.loading_progress()
	bar.share = ready_share
	if ready_share >= 1.0 and (_time >= SHORTEST or world.is_unattended()):
		_leave()


func _drift(view: ColorRect, seconds: float) -> void:
	var whole := PICTURE_SECONDS + BLEND_SECONDS
	view.material.set_shader_parameter("moment", minf(seconds / whole, 1.0) * 2.0 - 1.0)
	view.material.set_shader_parameter("shape", view.size.x / maxf(view.size.y, 1.0))


func _show_picture(view: ColorRect, index: int) -> void:
	var shown := PICTURES[_order[index]]
	view.material.set_shader_parameter("scene", _layer(shown[0], "scene"))
	view.material.set_shader_parameter("car", _layer(shown[0], "car"))
	view.material.set_shader_parameter("drift", shown[2])
	# "Raizan (real life: ...)" on two lines.
	var title: PackedStringArray = world.vehicle_title(shown[1]).trim_suffix(")").split(" (", true, 1)
	_vehicle.text = title[0]
	bar.vehicle = shown[1]
	_real_life.text = title[1] if title.size() > 1 else ""
	# Two pictures are in memory, and the next one is on its way.
	for layer: String in ["scene", "car"]:
		ResourceLoader.load_threaded_request(FOLDER % [PICTURES[_order[(index + 1) % PICTURES.size()]][0], layer])


func _layer(picture_name: String, layer: String) -> Texture2D:
	var path := FOLDER % [picture_name, layer]
	if ResourceLoader.load_threaded_get_status(path) == ResourceLoader.THREAD_LOAD_INVALID_RESOURCE:
		return load(path)
	return ResourceLoader.load_threaded_get(path)


func _next_picture() -> void:
	# The two views change places.
	var view := old
	old = picture
	picture = view
	$Screen.move_child(old, picture.get_index())
	old.visible = true
	picture.visible = true
	old.material.set_shader_parameter("opacity", 1.0)
	picture.material.set_shader_parameter("opacity", 0.0)
	_old_time = _picture_time
	_picture_time = 0.0
	_index = (_index + 1) % PICTURES.size()
	_show_picture(picture, _index)


func _show_line() -> void:
	if _lines.is_empty():
		return
	var line := int(_time / FACT_SECONDS) % _lines.size()
	if line != _line:
		_line = line
		_fact.text = _lines[line]
	var since := fmod(_time, FACT_SECONDS)
	_fact.modulate.a = smoothstep(0.0, 0.35, since) * smoothstep(FACT_SECONDS, FACT_SECONDS - 0.3, since)


func _leave() -> void:
	_leaving = true
	world.begin()
	if world.is_unattended():
		queue_free()
		return
	_fact.modulate.a = 1.0
	var fade := create_tween()
	fade.tween_property(screen, "modulate:a", 0.0, FADE_SECONDS)
	fade.tween_callback(queue_free)
