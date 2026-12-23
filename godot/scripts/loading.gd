extends CanvasLayer
## Picture with a slow zoom, the name of the area and a few facts, until the
## ground around the car is ready.

const SHORTEST := 5.0
const FACT_SECONDS := 5.0
const ZOOM_PER_SECOND := 0.008
const FADE_SECONDS := 0.8
const Kit := preload("res://scripts/ui_kit.gd")

@onready var world: DriveWorld = $"../World"
@onready var screen: Control = $Screen
@onready var picture: TextureRect = $Screen/Picture
@onready var fact: Label = $Screen/Rows/Fact
@onready var progress: ProgressBar = $Screen/Rows/Progress

var _time := 0.0
var _leaving := false


func _ready() -> void:
	$Screen/Rows/Name.add_theme_font_override("font", Kit.bold())
	$Screen/Rows/Name.add_theme_color_override("font_color", Kit.GOLD)
	fact.add_theme_color_override("font_color", Kit.CREAM)
	Kit.bar(progress, Kit.GOLD)
	$Screen/Rows/Name.text = world.region_name()
	$Screen/Rows/Attribution.text = world.attribution()
	var error := world.error_message()
	if error:
		$Screen/Rows/Name.text = "Lintas Nusa"
		fact.text = error
		progress.visible = false
		picture.modulate = Color(0.35, 0.35, 0.35)
		set_process(false)


func _process(delta: float) -> void:
	_time += delta
	picture.pivot_offset = picture.size * Vector2(0.55, 0.45)
	picture.scale = Vector2.ONE * (1.0 + _time * ZOOM_PER_SECOND)
	if _leaving:
		return
	var facts := world.facts()
	if facts:
		fact.text = facts[int(_time / FACT_SECONDS) % facts.size()]
	var ready_share := world.loading_progress()
	progress.value = ready_share
	if ready_share >= 1.0 and (_time >= SHORTEST or world.is_unattended()):
		_leave()


func _leave() -> void:
	_leaving = true
	world.begin()
	if world.is_unattended():
		queue_free()
		return
	var fade := create_tween()
	fade.tween_property(screen, "modulate:a", 0.0, FADE_SECONDS)
	fade.tween_callback(queue_free)
