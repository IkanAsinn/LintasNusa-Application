extends Control
## The name of the city or regency that the player has come to. It drops in from
## the top of the screen, stays for a moment and goes up again.

const Kit := preload("res://scripts/ui_kit.gd")
const TOP := 74.0
const STAYS := 1.8

var _name := Kit.label("", 82, Kit.CREAM, _letters())
var _line := Kit.label("", 24, Kit.CREAM)
var _road := ColorRect.new()
var _count := 0
var _tween: Tween


static func _letters() -> FontVariation:
	var font := Kit.bold(0.18)
	font.spacing_glyph = 5
	return font


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	modulate.a = 0.0
	_road.color = Kit.GOLD
	_road.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for text: Label in [_name, _line]:
		text.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.55))
		text.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.35))
		text.add_theme_constant_override("shadow_offset_y", 4)
		text.add_theme_constant_override("shadow_outline_size", 12)
		text.add_theme_constant_override("outline_size", 6)
		text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		add_child(text)
	add_child(_road)


func show_area(v: Dictionary, allowed: bool) -> void:
	visible = allowed
	if not allowed or v.area_count == _count:
		return
	_count = v.area_count
	_name.text = v.area
	_line.text = v.area_line
	for text: Label in [_name, _line]:
		text.reset_size()
	var wide := maxf(_name.size.x, _line.size.x)
	size = Vector2(wide, _name.size.y + _line.size.y + 10.0)
	# A long name still has room between the cards.
	var screen := get_viewport_rect().size.x
	var small := minf(1.0, screen * 0.56 / wide)
	scale = Vector2.ONE * small
	position.x = (screen - wide * small) / 2.0
	_name.position = Vector2((wide - _name.size.x) / 2.0, 0.0)
	_road.position = Vector2(0.0, _name.size.y - 2.0)
	_road.size = Vector2(_name.size.x, 5.0)
	_road.position.x = _name.position.x
	_road.pivot_offset.x = _road.size.x / 2.0
	_line.position = Vector2((wide - _line.size.x) / 2.0, _name.size.y + 8.0)
	_play(size.y * small)


func _play(height: float) -> void:
	if _tween:
		_tween.kill()
	position.y = -height
	modulate.a = 0.0
	_road.scale.x = 0.0
	_line.modulate.a = 0.0
	_tween = create_tween()
	_tween.tween_property(self, "position:y", TOP, 0.55).set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	_tween.parallel().tween_property(self, "modulate:a", 1.0, 0.35)
	_tween.parallel().tween_property(_road, "scale:x", 1.0, 0.45).set_delay(0.3).set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	_tween.parallel().tween_property(_line, "modulate:a", 1.0, 0.3).set_delay(0.45)
	_tween.tween_interval(STAYS)
	_tween.tween_property(self, "position:y", -height, 0.4).set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_IN)
	_tween.parallel().tween_property(self, "modulate:a", 0.0, 0.35)
