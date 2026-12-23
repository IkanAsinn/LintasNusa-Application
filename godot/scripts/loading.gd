extends CanvasLayer
## Pictures from the game, the name of the area, facts and tips, until the
## ground around the car is ready.

const Kit := preload("res://scripts/ui_kit.gd")
const BATIK := preload("res://shaders/batik.gdshader")
const LAYERS := preload("res://shaders/loading_picture.gdshader")
## Scene, car, and how far the car drifts the way it faces, in screen widths.
const PICTURES: Array[Array] = [
	[preload("res://assets/loading/station_scene.webp"), preload("res://assets/loading/station_car.webp"), -0.022],
	[preload("res://assets/loading/morning_scene.webp"), preload("res://assets/loading/morning_car.webp"), 0.022],
	[preload("res://assets/loading/village_scene.webp"), preload("res://assets/loading/village_car.webp"), -0.022],
	[preload("res://assets/loading/explorer_scene.webp"), preload("res://assets/loading/explorer_car.webp"), -0.022],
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
var _index := 0
var _leaving := false
var _lines := PackedStringArray()
var _line := -1
var _fact := Kit.label("", 25, Kit.CREAM)


func _ready() -> void:
	# Another picture comes first every time.
	_index = randi() % PICTURES.size() if not world.is_unattended() else 0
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

	var box := Kit.card(Kit.GOLD, SIDE_BOTTOM, 0.0)
	box.content_margin_left = 0.0
	box.content_margin_bottom = 5.0
	card.add_theme_stylebox_override("panel", box)
	var error := world.error_message()
	_add_header("Lintas Nusa" if error else world.region_name(), "" if error else world.attribution())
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


func _add_header(title: String, below: String) -> void:
	var header := ColorRect.new()
	header.custom_minimum_size.y = 92.0
	var batik := ShaderMaterial.new()
	batik.shader = BATIK
	batik.set_shader_parameter("slant", 0.35)
	header.material = batik
	header.resized.connect(func() -> void: batik.set_shader_parameter("size", header.size))
	var words := VBoxContainer.new()
	words.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	words.offset_left = 28.0
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	words.add_theme_constant_override("separation", -4)
	words.add_child(Kit.label(title, 40, Kit.CREAM, Kit.bold()))
	if below:
		words.add_child(Kit.label(below, 18, Color(Kit.CREAM, 0.9)))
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
	view.material.set_shader_parameter("scene", PICTURES[index][0])
	view.material.set_shader_parameter("car", PICTURES[index][1])
	view.material.set_shader_parameter("drift", PICTURES[index][2])


func _next_picture() -> void:
	_show_picture(old, _index)
	old.visible = true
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
