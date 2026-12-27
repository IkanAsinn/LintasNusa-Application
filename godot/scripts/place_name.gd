extends PanelContainer
## A small card with the name of the city or regency that the player has come
## to. It drops in from the top of the screen, stays for a moment and goes up.

const Kit := preload("res://scripts/ui_kit.gd")
const TOP := 30.0
const STAYS := 2.2

var _name := Kit.label("", 24, Kit.CREAM, Kit.bold())
var _line := Kit.label("", 15, Kit.SOFT)
var _count := 0
var _tween: Tween


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	modulate.a = 0.0
	var card := Kit.card(Kit.GOLD, SIDE_TOP, 10.0)
	card.content_margin_left = 20.0
	card.content_margin_right = 20.0
	add_theme_stylebox_override("panel", card)
	var rows := VBoxContainer.new()
	rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rows.add_theme_constant_override("separation", -2)
	add_child(rows)
	for text: Label in [_name, _line]:
		text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		rows.add_child(text)


func show_area(v: Dictionary, allowed: bool) -> void:
	visible = allowed
	if not allowed or v.area_count == _count:
		return
	_count = v.area_count
	_name.text = v.area
	_line.text = v.area_line
	size = get_combined_minimum_size()
	position.x = (get_viewport_rect().size.x - size.x) / 2.0
	_play()


func _play() -> void:
	if _tween:
		_tween.kill()
	var above := -size.y - 20.0
	position.y = above
	modulate.a = 1.0
	_tween = create_tween()
	_tween.tween_property(self, "position:y", TOP, 0.4).set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	_tween.tween_interval(STAYS)
	_tween.tween_property(self, "position:y", above, 0.35).set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_IN)
	_tween.tween_property(self, "modulate:a", 0.0, 0.05)
