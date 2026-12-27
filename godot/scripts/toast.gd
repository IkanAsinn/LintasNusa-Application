extends PanelContainer
## A short message that slides in and fades out by itself.

const Kit := preload("res://scripts/ui_kit.gd")

var _text := Kit.label("", 23, Kit.CREAM)
var _tween: Tween
var _shown := ""


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	add_theme_stylebox_override("panel", Kit.card(Kit.TEAL, SIDE_LEFT, 12.0))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 14)
	add_child(row)
	var badge := Kit.label("i", 20, Kit.INK, Kit.bold())
	var round := StyleBoxFlat.new()
	round.bg_color = Kit.TEAL
	round.set_corner_radius_all(16)
	badge.add_theme_stylebox_override("normal", round)
	badge.custom_minimum_size = Vector2(32.0, 32.0)
	badge.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	badge.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	row.add_child(badge)
	row.add_child(_text)
	modulate.a = 0.0


func say(text: String) -> void:
	if text == _shown:
		return
	_shown = text
	if _tween:
		_tween.kill()
	_tween = create_tween()
	if text == "":
		_tween.tween_property(self, "modulate:a", 0.0, 0.35)
		return
	_text.text = text
	reset_size()
	pivot_offset = size / 2.0
	scale = Vector2(0.92, 0.92)
	_tween.set_parallel()
	_tween.tween_property(self, "modulate:a", 1.0, 0.15)
	_tween.tween_property(self, "scale", Vector2.ONE, 0.28).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)
